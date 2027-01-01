use super::super::{GpuMemoryAllocation, GpuMemoryShare, GpuOpen};
use super::*;
use crate::answer::{unmodelled, HypercallRefusal};
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{GPU_MEMORY_ALLOCATE, GPU_OPEN};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's `gpu_context_allocate`
/// [OFW-4.93 lv2_kernel a:0x80000000000EBE48].
const KERNEL_SC: u64 = 0x8000_0000_000E_BE48;

/// The memory handle of slot 0.
const FIRST_MEMORY: u64 = 0x5A5A_5A5A;

const REGIONS: GpuRegions = GpuRegions {
    local_memory: 0x7000_2000_0000,
    lv1_area: 0x4000_0003_0000,
    kept_area: 0x4800_0010_0000,
    register_area: 0x4400_000A_0000,
};

pub(super) fn request(number: u64, r3: u64, r4: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[0] = r3;
    inputs[1] = r4;
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(49_263),
        time_base: 0,
    }
}

/// An open whose allocations hold the slots of `memory`.
fn opened(memory: &[u32]) -> GpuState {
    let mut state = GpuState::default();
    state.apply(GpuChange::Opened {
        open: GpuOpen { r3: 0 },
        regions: REGIONS,
    });
    for &slot in memory {
        state.apply(GpuChange::MemoryAllocated {
            slot,
            allocation: GpuMemoryAllocation {
                lpar_address: REGIONS.local_memory,
                shares: [GpuMemoryShare::default(); 5],
            },
        });
    }
    state
}

/// Runs the call and applies its changes. The result is r3, then r4 to
/// r8, after a check that r9 and r10 are 0.
fn run(state: &mut GpuState, handle: u64, mode: u64) -> (u64, [u64; 5]) {
    let call = request(GPU_CONTEXT_ALLOCATE, handle, mode);
    let disposition = allocate(&call, Some("4.93"), state);
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("not answered: {disposition:?}");
    };
    let outputs = answer.outputs().expect("a table answer");
    assert_eq!(outputs[5..], [0; 2]);
    for change in answer.changes {
        let crate::StateChange::Gpu(change) = change else {
            panic!("not a GPU change: {change:?}");
        };
        state.apply(*change);
    }
    (answer.r3, outputs[..5].try_into().expect("r4 to r8"))
}

/// `state` with a FIFO pause count of `pauses`.
fn with_pauses(mut state: GpuState, pauses: u32) -> GpuState {
    state.apply(GpuChange::FifoPausesSet(pauses));
    state
}

/// - [OFW-4.93 lv1 a:0x20FA40-0x20FA80] stores the five outputs.
/// - [OFW-4.93 lv1 a:0x20F9E0-0x20FA18] gives an open three contexts.
/// - [OFW-4.93 lv1 a:0x20FA0C-0x20FA10] fails a fourth one with no resume.
#[test]
fn each_context_gets_the_next_unit_of_each_region_until_three_exist() {
    let mut state = opened(&[0]);
    #[rustfmt::skip]
    let contexts = [
        [0x5555_5555, 0x4400_000A_0000, 0x4000_0003_0000, 0x4800_0010_0000, 0x1_0000],
        [0x5555_5554, 0x4400_000A_1000, 0x4000_0003_4000, 0x4800_0011_0000, 0x1_0000],
        [0x5555_5557, 0x4400_000A_2000, 0x4000_0003_8000, 0x4800_0012_0000, 0x1_0000],
    ];
    for expected in contexts {
        assert_eq!(run(&mut state, FIRST_MEMORY, 0x820), (0, expected));
    }
    let paused_once = with_pauses(state.clone(), 1);
    assert_eq!(
        run(&mut state, FIRST_MEMORY, 0x820),
        (GPU_CONTEXT_ALLOCATE_FULL_R3, [0; 5])
    );
    assert_eq!(state, paused_once);
}

/// - [OFW-4.93 lv1 a:0x20F81C-0x20F820] pauses the FIFO.
/// - [OFW-4.93 lv1 a:0x21C280-0x21C2D8] pauses and resumes in the constructor.
/// - [OFW-4.93 lv1 a:0x20FA98-0x20FA9C] resumes the paused FIFO.
/// - [OFW-4.93 lv1 a:0x21B714-0x21B734] keeps a pause count of 0.
#[test]
fn a_new_context_keeps_the_pause_count_unless_a_pause_wraps_it() {
    let cases = [
        (0, 0),
        (2, 2),
        (u32::MAX - 2, u32::MAX - 2),
        (u32::MAX - 1, 0),
        (u32::MAX, 0),
    ];
    for (pauses, left) in cases {
        let mut state = with_pauses(opened(&[0]), pauses);
        assert_eq!(run(&mut state, FIRST_MEMORY, 0x820).0, 0, "{pauses}");
        let device = state.device().expect("an open");
        assert_eq!(device.fifo_pauses, left, "{pauses}");
    }
}

#[test]
fn a_context_keeps_its_memory_slot_and_its_whole_system_mode() {
    let mut state = opened(&[0, 3]);
    let mode = 0xFEDC_BA98_7654_3210;
    run(&mut state, FIRST_MEMORY ^ 3, mode);
    let kept = GpuContext {
        memory_slot: 3,
        system_mode: mode,
    };
    assert_eq!(state.contexts(), &BTreeMap::from([(0, kept)]));
}

/// - [OFW-4.93 lv1 a:0x20F7B8-0x20F820] pauses the FIFO of an open GPU.
/// - [OFW-4.93 lv1 a:0x20F9A8-0x20F9AC] checks the GPU object.
/// - [OFW-4.93 lv1 a:0x20F9D8-0x20F9DC] checks the memory allocation.
/// - [OFW-4.93 lv1 a:0x20F9E0-0x20FA18] then searches for a free slot.
/// - [OFW-4.93 lv1 a:0x20F860-0x20F964] fails the call with no resume.
#[test]
fn a_call_with_no_such_memory_gets_illegal_parameter_and_leaves_a_pause() {
    let mut full = opened(&[0]);
    for _ in 0..3 {
        run(&mut full, FIRST_MEMORY, 0);
    }
    let first = || opened(&[0]);
    #[rustfmt::skip]
    let cases = [
        ("no GPU open", GpuState::default(), FIRST_MEMORY, GpuState::default()),
        ("no allocation", opened(&[]), FIRST_MEMORY, with_pauses(opened(&[]), 1)),
        ("the handle of a free slot", first(), FIRST_MEMORY ^ 1, with_pauses(first(), 1)),
        (
            "a handle past the last slot, with 4 pauses",
            with_pauses(first(), 4), FIRST_MEMORY ^ 16, with_pauses(first(), 5),
        ),
        (
            "a free slot's handle with each context held",
            full.clone(), FIRST_MEMORY ^ 1, with_pauses(full, 1),
        ),
    ];
    for (name, mut state, handle, left) in cases {
        assert_eq!(
            run(&mut state, handle, 0x820),
            (GPU_CONTEXT_ALLOCATE_R3, [0; 5]),
            "{name}"
        );
        assert_eq!(state, left, "{name}");
    }
}

#[test]
fn an_unread_firmware_is_refused_by_name() {
    let call = request(GPU_CONTEXT_ALLOCATE, FIRST_MEMORY, 0x820);
    for firmware in [None, Some("4.92"), Some("3.70")] {
        assert_eq!(
            allocate(&call, firmware, &opened(&[0])),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: GPU_CONTEXT_ALLOCATE,
                unit: UnitId::new(1),
                pc: KERNEL_SC,
                what: unmodelled(
                    "a gpu_context_allocate at a firmware whose lv1 handler is not read"
                ),
            }),
            "{firmware:?}"
        );
    }
}

#[test]
fn the_dispatch_keeps_the_context_that_follows_an_allocation() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.dispatch(&request(GPU_OPEN, 0, 0));
    hv.dispatch(&request(GPU_MEMORY_ALLOCATE, 0x10_0000, 0));
    let before = hv.sync_term();
    hv.dispatch(&request(GPU_CONTEXT_ALLOCATE, FIRST_MEMORY, 0x820));
    let slots: Vec<_> = hv.groups().gpu().contexts().keys().copied().collect();
    assert_eq!(slots, [0]);
    assert_ne!(hv.sync_term(), before);
}
