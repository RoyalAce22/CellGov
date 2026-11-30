//! The object ids of a logical SPE construct. lv1 gives a new object the
//! lowest free id of the partition's object table
//! [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C], so the captured spe id is lv1's
//! answer only while each lower id is held.

use cellgov_ps3_abi::lv1::io_irq_outlet::GAME_OS_IO_IRQ_OUTLETS;
use cellgov_ps3_abi::lv1::spe::GAME_OS_SPE_CALLS;

use super::tests::{after_boot_ports, memory, request};
use super::*;
use crate::group::interrupt::event_port::EventReceivePortState;
use crate::group::interrupt::object_table::support::boot_space_and_ports;

const LOWER_FREE: &str =
    "a logical SPE construct while a lower object id is free, so lv1 would give it that id";

const SPE_HELD: &str = "a logical SPE construct whose spe id the hypervisor already holds";

const OUTLET_HELD: &str = "a logical SPE construct whose outlet id the hypervisor already holds";

fn boot_call() -> &'static GameOsSpeCall {
    &GAME_OS_SPE_CALLS[0].calls[0]
}

fn refused(what: &'static str) -> HypercallDisposition {
    let r = request();
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: CONSTRUCT_LOGICAL_SPE,
        unit: r.unit,
        pc: r.pc,
        what,
    })
}

/// The answer to the boot call with the ports `ports`, the boot address
/// space and no logical SPE.
fn answer(ports: &EventReceivePortState) -> HypercallDisposition {
    construct(
        &request(),
        Some("4.93"),
        &memory(Some(5)),
        boot_space_and_ports(ports),
        &HeldRegions::default(),
    )
}

/// The 4.93 kernel's boot ports below the boot SPE's captured id.
fn boot_ports() -> EventReceivePortState {
    after_boot_ports(&LogicalSpeState::default()).ports.clone()
}

#[test]
fn each_boot_port_id_left_free_below_the_spe_id_is_a_lower_free_refusal() {
    let boot = boot_ports();
    let ids: Vec<u64> = boot.ports().keys().copied().collect();
    assert_eq!(ids, (3..boot_call().id).collect::<Vec<u64>>());
    for free in ids {
        let mut ports = EventReceivePortState::default();
        for (_, port) in boot.ports().iter().filter(|(&id, _)| id != free) {
            ports.construct(*port);
        }
        assert_eq!(answer(&ports), refused(LOWER_FREE), "id {free} free");
    }
}

#[test]
fn a_construct_on_a_fresh_table_is_a_lower_free_refusal() {
    assert_eq!(
        answer(&EventReceivePortState::default()),
        refused(LOWER_FREE)
    );
}

#[test]
fn a_port_or_an_outlet_that_holds_the_spe_id_is_a_held_refusal() {
    let mut port = boot_ports();
    port.construct(EventReceivePort::new(boot_call().id));
    assert_eq!(answer(&port), refused(SPE_HELD));
    let mut outlet = boot_ports();
    outlet.construct_outlet(EventReceivePort::new(boot_call().id));
    assert_eq!(answer(&outlet), refused(SPE_HELD));
}

#[test]
fn a_port_or_an_outlet_that_holds_an_outlet_id_is_a_held_refusal() {
    let outlets = boot_call().outlets;
    assert_eq!(outlets.len(), 3);
    for id in outlets {
        let mut port = boot_ports();
        port.construct(EventReceivePort::new(id));
        assert_eq!(answer(&port), refused(OUTLET_HELD), "port {id}");
        let mut outlet = boot_ports();
        outlet.construct_outlet(EventReceivePort::new(id));
        assert_eq!(answer(&outlet), refused(OUTLET_HELD), "outlet {id}");
    }
}

#[test]
fn each_firmware_with_a_boot_spe_call_has_a_held_object_id_source() {
    assert!(!GAME_OS_SPE_CALLS.is_empty());
    for calls in GAME_OS_SPE_CALLS {
        assert!(
            GAME_OS_IO_IRQ_OUTLETS
                .iter()
                .any(|source| source.firmware == calls.firmware),
            "{}",
            calls.firmware
        );
    }
}

#[test]
fn the_boot_call_is_answered_while_the_id_between_the_spe_and_its_outlets_is_free() {
    let boot = boot_ports();
    let between = boot_call().id + 1;
    assert!(between < boot_call().outlets[0]);
    assert!(boot.port(between).is_none() && boot.outlet(between).is_none());
    let HypercallDisposition::Answered(answer) = answer(&boot) else {
        panic!("refused");
    };
    assert_eq!(
        answer.outputs().map(|outputs| outputs[5]),
        Some(boot_call().id)
    );
}
