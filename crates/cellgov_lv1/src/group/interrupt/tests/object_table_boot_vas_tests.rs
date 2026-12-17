use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::CONSTRUCT_EVENT_RECEIVE_PORT;
use cellgov_ps3_abi::lv1::event_port::game_os_port_id;
use cellgov_time::GuestTicks;

use super::support::{boot_objects_below, first_port_id, BootObjects};
use super::*;
use crate::answer::{HypercallDisposition, HypercallRefusal};
use crate::request::HypercallRequest;
use crate::Hypervisor;

/// The vas id that the console capture `tests/micro/lv2/lv2_vas_boot_record`
/// reads from the 4.93 kernel's record of its boot address space.
const BOOT_VAS_ID: u64 = 2;

/// The `sc` of the 4.93 kernel's first port call, in the setup of a
/// thread's record [OFW-4.93 lv2_kernel a:0x8000000000007d8c].
const RECORD: u64 = 0x8000_0000_0000_7d8c;

/// Thread 0's port call at `RECORD`.
fn record_call() -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONSTRUCT_EVENT_RECEIVE_PORT,
        inputs: [0; 8],
        pc: RECORD,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(52_118),
        time_base: 0,
    }
}

#[test]
fn the_first_port_id_is_a_lower_free_refusal_until_the_boot_address_space_holds_its_vas_id() {
    let first = first_port_id();
    assert_eq!(first, BOOT_VAS_ID + 1);
    assert_eq!(
        BootObjects::default().table().check_captured("4.93", first),
        Err(CapturedIdRefusal::LowerFree)
    );
    assert_eq!(
        boot_objects_below(first)
            .table()
            .check_captured("4.93", first),
        Ok(())
    );
}

#[test]
fn the_boot_address_space_is_the_only_object_below_the_first_port_id() {
    let boot = boot_objects_below(first_port_id());
    let held: Vec<u64> = (0..32).filter(|&id| boot.table().holds(id)).collect();
    assert_eq!(held, [BOOT_VAS_ID]);
    assert_eq!(
        boot.table().check_captured("4.93", BOOT_VAS_ID),
        Err(CapturedIdRefusal::Held)
    );
}

#[test]
fn a_port_call_before_the_boot_address_space_is_refused_and_keeps_no_port() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let r = record_call();
    assert_eq!(
        hv.dispatch(&r),
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
            number: CONSTRUCT_EVENT_RECEIVE_PORT,
            unit: r.unit,
            pc: r.pc,
            what: "an event receive port call while a lower object id is free, so lv1 would give it that id",
        })
    );
    assert!(hv.event_receive_ports().ports().is_empty());
}

#[test]
fn a_port_call_after_the_boot_address_space_gets_its_captured_id() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.hold_boot_address_space();
    let id = game_os_port_id("4.93", 0, RECORD).expect("thread 0's record port id");
    assert_eq!(id, first_port_id());
    let HypercallDisposition::Answered(answer) = hv.dispatch(&record_call()) else {
        panic!("refused");
    };
    assert_eq!(answer.outputs().map(|outputs| outputs[0]), Some(id));
    assert!(hv.event_receive_ports().port(id).is_some());
}

#[test]
fn holding_the_boot_address_space_twice_keeps_one_address_space() {
    let mut hv = Hypervisor::new();
    hv.hold_boot_address_space();
    hv.hold_boot_address_space();
    hv.hold_boot_objects_below(first_port_id());
    let spaces = hv.groups().memory().spaces().spaces();
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0].vas_id, BOOT_VAS_ID);
}

#[test]
fn the_boot_address_space_is_held_only_below_a_bound_above_its_vas_id() {
    let held_below = |bound: u64| {
        let mut hv = Hypervisor::new();
        hv.hold_boot_objects_below(bound);
        hv.groups().memory().spaces().spaces().len()
    };
    assert_eq!(held_below(BOOT_VAS_ID - 1), 0);
    assert_eq!(held_below(BOOT_VAS_ID), 0);
    assert_eq!(held_below(BOOT_VAS_ID + 1), 1);
}
