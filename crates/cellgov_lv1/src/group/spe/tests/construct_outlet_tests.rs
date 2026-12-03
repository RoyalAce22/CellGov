//! The construct of the 4.93 kernel's boot SPE gives the interrupt group
//! the SPE's three irq outlets, with the ids that the capture
//! `lv2_logical_spe_object` reads.

use super::*;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{CONSTRUCT_VIRTUAL_ADDRESS_SPACE, SET_SPE_TRANSITION_NOTIFIER};
use cellgov_ps3_abi::lv1::spe::GAME_OS_SPE_CALLS;
use cellgov_time::GuestTicks;

/// A thread 0 call of hypercall `number` at the `sc` address `pc`.
fn call(number: u64, pc: u64, inputs: [u64; 8]) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs,
        pc,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::ZERO,
    }
}

/// A 4.93 hypervisor after the kernel's address space and its boot
/// construct [OFW-4.93 lv2_kernel a:0x800000000004f188].
fn constructed() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let space = call(
        CONSTRUCT_VIRTUAL_ADDRESS_SPACE,
        0,
        [0, 2, 0x1014_0000_0000_0000, 0, 0, 0, 0, 0],
    );
    assert!(
        matches!(hv.dispatch(&space), HypercallDisposition::Answered(_)),
        "address space: {:?}",
        hv.refusal()
    );
    hv.hold_boot_objects_below(GAME_OS_SPE_CALLS[0].calls[0].id);
    let construct = call(
        CONSTRUCT_LOGICAL_SPE,
        0x8000_0000_0004_f188,
        [12, 12, 12, 12, 12, 2, 1, 0],
    );
    assert!(
        matches!(hv.dispatch(&construct), HypercallDisposition::Answered(_)),
        "construct: {:?}",
        hv.refusal()
    );
    hv
}

/// The ids of the boot SPE's three outlets in the capture, or `None` when
/// the probe has no capture under the reference profile.
fn captured_outlets() -> Option<[u64; 3]> {
    let [Some(a), Some(b), Some(c)] =
        ["outlet_0", "outlet_1", "outlet_2"].map(super::capture_tests::captured)
    else {
        return None;
    };
    Some([a, b, c])
}

#[test]
fn the_hypervisor_keeps_the_boot_spe_s_three_outlets_unconnected_and_adds_no_port() {
    let Some(outlets) = captured_outlets() else {
        return;
    };
    let hv = constructed();
    let held: Vec<EventReceivePort> = hv
        .event_receive_ports()
        .outlets()
        .values()
        .copied()
        .collect();
    assert_eq!(held, outlets.map(EventReceivePort::new));
    let mut boot = Hypervisor::new();
    boot.hold_boot_objects_below(GAME_OS_SPE_CALLS[0].calls[0].id);
    assert!(!boot.event_receive_ports().ports().is_empty());
    assert_eq!(
        hv.event_receive_ports().ports(),
        boot.event_receive_ports().ports()
    );
}

/// An outlet holds the port's class at +48 but another word at +136. So
/// it fails the worker's +136 check [OFW-4.93 lv1 a:0x2FCE28-0x2FCE34],
/// which returns `LV1_NO_ENTRY` marked for r5
/// [OFW-4.93 lv1 a:0x2FCD78-0x2FCD88].
#[test]
fn the_transition_notifier_call_answers_no_entry_for_an_outlet_as_its_port() {
    let (Some(spe), Some(outlets)) = (super::capture_tests::captured("spe_id"), captured_outlets())
    else {
        return;
    };
    let mut hv = constructed();
    for outlet in outlets {
        let r = call(
            SET_SPE_TRANSITION_NOTIFIER,
            0,
            [spe, 1, outlet, 0, 0, 0, 0, 0],
        );
        assert_eq!(
            hv.dispatch(&r),
            HypercallDisposition::Answered(crate::answer::HypercallAnswer::lv1_status(
                0x0000_0004_FFFF_FFFA,
                []
            )),
            "outlet {outlet}"
        );
    }
}
