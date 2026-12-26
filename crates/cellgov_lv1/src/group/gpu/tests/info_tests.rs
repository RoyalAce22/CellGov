use super::*;
use crate::answer::HypercallRefusal;
use crate::group::gpu::device_map::tests as map;
use crate::group::gpu::storage::tests::Machine;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::GPU_OPEN;
use cellgov_ps3_abi::lv1::gpu::GPU_CHIP_VALUES_CAPTURE;

/// The `sc` of the 4.93 kernel's syscall 679
/// [OFW-4.93 lv2_kernel a:0x80000000000EA570].
const KERNEL_SC: u64 = 0x8000_0000_000E_A570;

fn request(mode: u64) -> HypercallRequest {
    HypercallRequest {
        number: GPU_GET_INFO,
        pc: KERNEL_SC,
        ..map::request(mode)
    }
}

fn opened() -> GpuState {
    map::opened(0).gpu().clone()
}

/// The r3 and the outputs of an answer that changes no state.
fn answered(mode: u64, state: &GpuState) -> (u64, [u64; 7]) {
    let disposition = get_info(&request(mode), Some("4.93"), state);
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("not answered: {disposition:?}");
    };
    assert!(answer.changes.is_empty());
    (answer.r3, answer.outputs().expect("a table answer"))
}

fn refusal(what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: GPU_GET_INFO,
        unit: UnitId::new(1),
        pc: KERNEL_SC,
        what,
    })
}

/// - [OFW-4.93 lv1 a:0x214854-0x2148C4] stores the clocks in Hz.
/// - [OFW-4.93 lv1 a:0x214BD4-0x214BF8] stores the masks.
/// - [OFW-4.93 lv1 a:0x20E820-0x20E8CC] makes the same reads for mode 3.
#[test]
fn mode_3_gives_the_values_that_lv1_wrote_in_the_console_s_driver_info_block() {
    let path = cellgov_micro_suite::required_capture!(GPU_CHIP_VALUES_CAPTURE, "cgov_frame.bin");
    let words: Vec<u32> = cellgov_micro_suite::frame_payload(&path)
        .chunks_exact(4)
        .map(|word| u32::from_be_bytes(word.try_into().expect("4 bytes")))
        .collect();
    let [status, 0, 0x211, 1, core, memory, counts, masks] = words[..] else {
        panic!("not a driver info block of a game: {words:x?}");
    };
    assert_eq!(status, 0, "the probe ran to its end");
    let [first, second] = [masks >> 16, masks >> 8 & 0xFF];
    assert_eq!(
        [first.count_ones(), 4 * second.count_ones()],
        [counts >> 24, counts >> 16 & 0xFF],
        "lv1's own counts of the masks"
    );
    let outputs = [memory / 1_000_000, core / 1_000_000, second, first, 0, 0, 0];
    assert_eq!(answered(3, &opened()), (0, outputs.map(u64::from)));
    let mut machine = Machine::at_gpu_open();
    assert_eq!(machine.call(GPU_OPEN, &[]), 0);
    let dispatched = machine.dispatch(GPU_GET_INFO, &[3]);
    let HypercallDisposition::Answered(answer) = dispatched else {
        panic!("not answered: {dispatched:?}");
    };
    assert_eq!(answer.outputs(), Some(outputs.map(u64::from)));
}

/// - [OFW-4.93 lv1 a:0x20E564-0x20E58C] checks for the GPU open first.
/// - [OFW-4.93 lv1 a:0x20E6E4-0x20E708] compares the low word of r3.
#[test]
fn the_low_word_of_r3_is_checked_after_the_open() {
    const ILLEGAL: u64 = 0xFFFF_FFEF;
    const NOT_IMPLEMENTED: u64 = 0xFFFF_FFEC;
    for mode in 0..=4 {
        assert_eq!(answered(mode, &GpuState::default()), (ILLEGAL, [0; 7]));
    }
    let state = opened();
    for mode in [0, 4, 0xFFFF_FFFF, 3 << 32] {
        assert_eq!(
            answered(mode, &state),
            (NOT_IMPLEMENTED, [0; 7]),
            "{mode:#x}"
        );
    }
    assert_eq!(answered(1 << 32 | 3, &state), answered(3, &state));
}

#[test]
fn a_call_with_no_sourced_answer_is_refused_by_name() {
    let unread = "a gpu_get_info at a firmware whose lv1 handler is not read";
    let cases = [
        (None, 3, unread),
        (Some("4.92"), 3, unread),
        (
            Some("4.93"),
            1,
            "a gpu_get_info of mode 1, which reads the rows 128, 192, 256 and 320 of the GPU \
             chip: no source gives their values",
        ),
        (
            Some("4.93"),
            2,
            "a gpu_get_info of mode 2, which reads the rows 0 and 64 of the GPU chip: no source \
             gives their values",
        ),
    ];
    for (firmware, mode, what) in cases {
        assert_eq!(
            get_info(&request(mode), firmware, &opened()),
            refusal(what),
            "{firmware:?} {mode}"
        );
    }
    // No image read gives the r3 of an unread firmware with no open.
    for firmware in [None, Some("4.92")] {
        let answer = get_info(&request(3), firmware, &GpuState::default());
        assert_eq!(answer, refusal(unread), "{firmware:?}, no open");
    }
}
