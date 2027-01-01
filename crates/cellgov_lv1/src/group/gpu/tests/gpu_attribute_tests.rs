use super::*;
use crate::answer::{unmodelled, HypercallRefusal};
use crate::group::gpu::device_map::tests as map;
use cellgov_event::UnitId;

/// The `sc` of the 4.93 kernel's syscall 677
/// [OFW-4.93 lv2_kernel a:0x80000000000E9928].
const KERNEL_SC: u64 = 0x8000_0000_000E_9928;

const ILLEGAL: u64 = 0xFFFF_FFEF;
const NOT_IMPLEMENTED: u64 = 0xFFFF_FFEC;

/// A call whose registers past r5 hold no zero.
fn request(operation: u64, r4: u64, r5: u64) -> HypercallRequest {
    let mut request = map::request(operation);
    request.inputs[1] = r4;
    request.inputs[2] = r5;
    HypercallRequest {
        number: GPU_ATTRIBUTE,
        pc: KERNEL_SC,
        ..request
    }
}

pub(super) fn opened() -> GpuState {
    map::opened(0).gpu().clone()
}

/// Runs the call at 4.93 and applies its changes. The result is r3, after
/// a check that r4 to r10 are 0.
pub(super) fn run(state: &mut GpuState, operation: u64, r4: u64, r5: u64) -> u64 {
    let disposition = attribute(&request(operation, r4, r5), Some("4.93"), state);
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("not answered: {disposition:?}");
    };
    assert_eq!(answer.outputs(), Some([0; 7]));
    // The model stops no output. lv1 has nothing to stop for a head above 1.
    let stops = operation == 0x203 || operation == 0x204 && r4 < 2;
    let stop = unmodelled("the stop of a display output");
    let assumed = (answer.r3 == 0 && stops).then_some(stop);
    assert_eq!(answer.assumed, assumed, "{operation:#x} {r4:#x}");
    for change in answer.changes {
        let crate::group::state::StateChange::Gpu(change) = change else {
            panic!("a change of another group: {change:?}");
        };
        state.apply(*change);
    }
    answer.r3
}

/// - [OFW-4.93 lv1 a:0x223B54-0x223B84] stores the output of a head.
/// - [OFW-4.93 lv1 a:0x222EEC-0x222F24] stores the flip check of a head.
/// - [OFW-4.93 lv1 a:0x210A00-0x210A10] turns r4 into 0 or 1.
/// - [OFW-4.93 lv1 a:0x223770] stores the coupling.
/// - [OFW-4.93 lv1 a:0x22378C-0x2237B0] keeps the flip mode of each head.
/// - [OFW-4.93 lv1 a:0x219220-0x219260] stores a register word.
#[test]
fn each_setting_operation_changes_its_own_part_of_the_display_state() {
    let open = GpuDisplay::default();
    let words = |words: &[(u32, u32)]| GpuDisplay {
        registers_88280: words.iter().copied().collect(),
        ..GpuDisplay::default()
    };
    #[rustfmt::skip]
    let cases = [
        (0x1, 0, 1, GpuDisplay { outputs: [1, 1], ..open.clone() }),
        (0x1, 1 << 32 | 1, 1 << 32, GpuDisplay { outputs: [0, 0], ..open.clone() }),
        (0x2, 1, 5, GpuDisplay { flip_checks: [false, true], ..open.clone() }),
        (0x2, 0, 0x8000_0000, GpuDisplay { flip_checks: [true, false], ..open.clone() }),
        (0x2, 0, 1 << 32, open.clone()),
        (0x3, 1, 0, GpuDisplay { coupled: true, ..open.clone() }),
        (0x3, 1 << 32, 0, GpuDisplay { coupled: true, ..open.clone() }),
        (0x3, 0, 1, open.clone()),
        (0x100, 0, 1, words(&[(0, 1)])),
        (0x100, 6, 1, words(&[(6, 1)])),
        (0x100, 7, 0xF_0300_F120, words(&[(7, 0x0300_F120)])),
        (0x100, 8, 1, words(&[(8, 1)])),
        (0x100, 30, 1, words(&[(30, 1)])),
        (0x100, 31, 0, words(&[(31, 0)])),
    ];
    for (operation, r4, r5, display) in cases {
        let (mut state, before) = (opened(), opened());
        let name = format!("{operation:#x} {r4:#x} {r5:#x}");
        assert_eq!(run(&mut state, operation, r4, r5), 0, "{name}");
        assert_eq!(state.display(), Some(&display), "{name}");
        assert_eq!(state.device(), before.device(), "{name}");
    }
    let mut state = opened();
    for (operation, r4) in [(0x2, 1), (0x3, 1)] {
        run(&mut state, operation, r4, 1);
        run(&mut state, operation, r4 * u64::from(operation == 0x2), 0);
        assert_eq!(state.display(), Some(&open), "{operation:#x} off again");
    }
    // Each operation keeps the settings that the earlier calls made.
    let mut state = opened();
    state.apply(GpuChange::FlipModeSet { head: 0, mode: 4 });
    let device = state.device().cloned();
    #[rustfmt::skip]
    let calls = [
        (0x1, 0, 1), (0x2, 1, 1), (0x100, 7, 9), (0x3, 1, 0),
        (0x1, 1, 0), (0x2, 0, 1), (0x100, 0, 3),
    ];
    for (operation, r4, r5) in calls {
        run(&mut state, operation, r4, r5);
    }
    let mut display = GpuDisplay {
        outputs: [1, 0],
        flip_checks: [true, true],
        coupled: true,
        registers_88280: [(0, 3), (7, 9)].into(),
    };
    assert_eq!(state.display(), Some(&display), "after each operation");
    run(&mut state, 0x3, 0, 0);
    display.coupled = false;
    assert_eq!(state.display(), Some(&display), "after the uncoupling");
    assert_eq!(state.device(), device.as_ref(), "the flip modes stay");

    // The uncoupling sets the stored flip mode of each head again, which
    // computes the length of its timer from the output
    // [OFW-4.93 lv1 a:0x223750-0x2237B0].
    let mut state = opened();
    let timed = |state: &GpuState| state.flips().heads.map(|head| head.timed_output);
    run(&mut state, 0x1, 0, 1);
    run(&mut state, 0x1, 1, 0);
    run(&mut state, 0x3, 1, 0);
    assert_eq!(
        timed(&state),
        [0, 1],
        "a new output and a coupling keep each"
    );
    run(&mut state, 0x3, 0, 0);
    assert_eq!(timed(&state), [1, 0], "an uncoupling computes both again");
}

/// - [OFW-4.93 lv1 a:0x223454-0x22350C] selects the value.
/// - [OFW-4.93 lv1 a:0x223FEC-0x223FF8] stores the words of the bytes.
/// - [OFW-4.93 lv1 a:0x223E08-0x223E0C] stores the flip modes.
/// - [OFW-4.93 lv1 a:0x223DE8-0x223DFC] stores the outputs.
#[test]
fn a_query_returns_the_value_of_the_head_in_r3() {
    let mut state = opened();
    #[rustfmt::skip]
    let cases = [
        (0, 1, 2), (1, 1, 2), (0, 2, 2), (1, 2, 2),
        (0, 0x10, 2), (1, 0x10, 2), (0, 0x11, 0), (1, 0x11, 1),
        (0, 0, 0), (0, 3, 0), (1, 0x12, 0), (1 << 32 | 1, 1 << 32 | 0x11, 1),
        (2, 0x11, 0xFF), (2, 0, 0xFF),
    ];
    for (head, value, r3) in cases {
        assert_eq!(
            run(&mut state, 0x202, head, value),
            r3,
            "{head:#x} {value:#x}"
        );
    }
    assert_eq!(state, opened(), "a query changes nothing");
    run(&mut state, 0x1, 1, 0);
    state.apply(GpuChange::FlipModeSet { head: 0, mode: 4 });
    let queried = [(1, 0x11), (0, 0x10), (1, 0x10)].map(|(r4, r5)| run(&mut state, 0x202, r4, r5));
    assert_eq!(queried, [0, 4, 2]);
}

/// - [OFW-4.93 lv1 a:0x21049C-0x2104C4] checks for the GPU open first.
/// - [OFW-4.93 lv1 a:0x223B5C-0x223B74] and
///   [OFW-4.93 lv1 a:0x222EF8-0x222F10] refuse a head or an output.
/// - [OFW-4.93 lv1 a:0x2191F0-0x21923C] refuses a register.
/// - [OFW-4.93 lv1 a:0x210708-0x210714] and
///   [OFW-4.93 lv1 a:0x21066C-0x21068C] refuse the operation.
/// - [OFW-4.93 lv1 a:0x2109C0-0x2109D0] drops the refusal of 0x204.
#[test]
fn a_call_that_changes_no_state_gets_the_r3_of_its_check() {
    #[rustfmt::skip]
    let cases = [
        (0x1, 2, 0, ILLEGAL), (0x1, 0, 2, ILLEGAL), (0x2, 2, 1, ILLEGAL),
        (0x100, 1, 0, NOT_IMPLEMENTED), (0x100, 5, 0, NOT_IMPLEMENTED),
        (0x100, 9, 0, NOT_IMPLEMENTED), (0x100, 29, 0, NOT_IMPLEMENTED),
        (0x100, 32, 0, NOT_IMPLEMENTED), (0x100, 1 << 32 | 7, 0, NOT_IMPLEMENTED),
        (0x0, 0, 0, NOT_IMPLEMENTED), (0x104, 0, 0, NOT_IMPLEMENTED),
        (0x200, 0, 0, NOT_IMPLEMENTED), (0x201, 0, 0, NOT_IMPLEMENTED),
        (0x205, 0, 0, NOT_IMPLEMENTED), (0x500, 1, 0, NOT_IMPLEMENTED),
        (0x501, 1, 0, NOT_IMPLEMENTED), (0x502, 1, 0, NOT_IMPLEMENTED),
        (1 << 32 | 1, 0, 1, NOT_IMPLEMENTED),
        (0x203, 0, 0, 0), (0x204, 0, 0, 0), (0x204, 1, 0, 0), (0x204, 2, 0, 0),
    ];
    for (operation, r4, r5, r3) in cases {
        let name = format!("{operation:#x} {r4:#x} {r5:#x}");
        let mut state = opened();
        assert_eq!(run(&mut state, operation, r4, r5), r3, "{name}");
        assert_eq!(state, opened(), "{name}");
        let mut no_open = GpuState::default();
        assert_eq!(
            run(&mut no_open, operation, r4, r5),
            ILLEGAL,
            "{name}, no open"
        );
    }
    // lv1 checks the open before it reads an operation that CellGov refuses.
    for operation in [0x105, 0x400, 0x401, 0x402, 0x403, 0x600] {
        let r3 = run(&mut GpuState::default(), operation, 0, 0);
        assert_eq!(r3, ILLEGAL, "{operation:#x}, no open");
    }
}

#[test]
fn a_call_with_no_sourced_answer_is_refused_by_name() {
    let unread = "a gpu_attribute at a firmware whose lv1 handler is not read";
    let idle = "a gpu_attribute operation 0x105, which checks in GPU registers 0x400300, \
                0x400700, 0x400760 and 0x400764 whether the GPU is idle";
    let unsent = "a gpu_attribute operation from 0x400 to 0x403 or 0x600, which the 4.93 kernel \
                  does not send";
    let cases = [
        (None, 0x1, unread),
        (Some("4.92"), 0x1, unread),
        (Some("4.93"), 0x105, idle),
        (Some("4.93"), 0x400, unsent),
        (Some("4.93"), 0x401, unsent),
        (Some("4.93"), 0x402, unsent),
        (Some("4.93"), 0x403, unsent),
        (Some("4.93"), 0x600, unsent),
    ];
    for (firmware, operation, what) in cases {
        assert_eq!(
            attribute(&request(operation, 0, 0), firmware, &opened()),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: GPU_ATTRIBUTE,
                unit: UnitId::new(1),
                pc: KERNEL_SC,
                what: unmodelled(what),
            }),
            "{firmware:?} {operation:#x}"
        );
    }
    // At an unread firmware, no source gives the r3 of a call with no open.
    for firmware in [None, Some("4.92")] {
        let answer = attribute(&request(0x1, 0, 0), firmware, &GpuState::default());
        let refused = matches!(
            answer,
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. })
                if what.thing == unread
        );
        assert!(refused, "{firmware:?}, no open: {answer:?}");
    }
}
