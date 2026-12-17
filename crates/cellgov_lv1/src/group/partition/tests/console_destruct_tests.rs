use super::*;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{
    LOGICAL_CONSOLE_CONSTRUCT, LOGICAL_CONSOLE_DESTRUCT, LOGICAL_CONSOLE_FLUSH,
    LOGICAL_CONSOLE_SEND, LOGICAL_CONSOLE_TRY_FLUSH,
};
use cellgov_time::GuestTicks;

/// The address of the 4.93 kernel's `sc` for hypercall 106
/// [OFW-4.93 lv2_kernel a:0x80000000000104e8].
const KERNEL_DESTRUCT_PC: u64 = 0x8000_0000_0001_04e8;

fn request(number: u64, console: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs: [console, 7, 7, 7, 7, 7, 7, 7],
        pc: KERNEL_DESTRUCT_PC,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(5),
        time_base: 0,
    }
}

/// The answer with the console gate off: lv1 puts 0 in r3 and does
/// nothing else [OFW-4.93 lv1 a:0x313070-0x313090]. The capture
/// `tests/micro/lv1/lv1_console_gate` reads the gate off at 4.93. CellGov
/// puts 0 in r4 to r10, which lv1 does not set.
fn gate_off_answer() -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(0, [0; 7]))
}

/// The calls whose workers lv1 makes a no-op with the gate off, ascending:
/// - 105 [OFW-4.93 lv1 a:0x312800-0x312814];
/// - 106;
/// - 109 [OFW-4.93 lv1 a:0x313314-0x313320];
/// - 231 [OFW-4.93 lv1 a:0x313258-0x313264].
const GATE_OFF_CALLS: [u64; 4] = [
    LOGICAL_CONSOLE_CONSTRUCT,
    LOGICAL_CONSOLE_DESTRUCT,
    LOGICAL_CONSOLE_FLUSH,
    LOGICAL_CONSOLE_TRY_FLUSH,
];

/// The calls whose workers read the console gate, ascending: each no-op
/// call and the send.
const GATED_CALLS: [u64; 5] = [
    LOGICAL_CONSOLE_CONSTRUCT,
    LOGICAL_CONSOLE_DESTRUCT,
    LOGICAL_CONSOLE_SEND,
    LOGICAL_CONSOLE_FLUSH,
    LOGICAL_CONSOLE_TRY_FLUSH,
];

/// The disposition of the call `number` with r3 = `console`, through the
/// registration, at the firmware `firmware`.
fn dispatch_at(firmware: Option<&str>, number: u64, console: u64) -> HypercallDisposition {
    let mut hv = Hypervisor::new();
    if let Some(firmware) = firmware {
        hv.set_firmware(firmware);
    }
    hv.dispatch(&request(number, console))
}

#[test]
fn a_4_93_gate_off_call_answers_0_in_r3_and_clears_r4_to_r10_for_any_console_id() {
    for number in GATE_OFF_CALLS {
        for console in [0, 1, 0xFFF, 0x1000, u64::MAX] {
            assert_eq!(
                dispatch_at(Some("4.93"), number, console),
                gate_off_answer(),
                "{number}: {console}"
            );
        }
    }
}

#[test]
fn a_gated_call_at_a_firmware_with_no_gate_capture_is_a_refusal() {
    let r = request(LOGICAL_CONSOLE_DESTRUCT, 1);
    for number in GATED_CALLS {
        for firmware in [None, Some("4.92"), Some("3.55")] {
            let d = dispatch_at(firmware, number, 1);
            assert!(
                matches!(
                    d,
                    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                        number: refused,
                        unit,
                        pc,
                        ..
                    }) if refused == number && unit == r.unit && pc == r.pc
                ),
                "{number}: {firmware:?}: {d:?}"
            );
        }
    }
}

#[test]
fn a_construct_after_a_destruct_answers_as_the_first_and_no_state_changes() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let before = hv.sync_term();
    let first = hv.dispatch(&request(LOGICAL_CONSOLE_CONSTRUCT, 1));
    let destruct = hv.dispatch(&request(LOGICAL_CONSOLE_DESTRUCT, 1));
    let second = hv.dispatch(&request(LOGICAL_CONSOLE_CONSTRUCT, 1));
    assert!(
        matches!(&first, HypercallDisposition::Answered(a) if a.r3 == 0),
        "{first:?}"
    );
    assert_eq!(destruct, gate_off_answer());
    assert_eq!(second, first);
    assert_eq!(hv.refusal(), None);
    assert_eq!(hv.sync_term(), before);
    assert!(hv.console_text().is_empty());
    assert!(hv.witnesses().is_empty());
}
