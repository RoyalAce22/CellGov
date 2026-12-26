use super::tests::{boot_ports, boot_spes, constructed, refused, request, table, LOWER_FREE};
use super::*;
use crate::group::interrupt::event_port::EventReceivePortState;
use crate::group::interrupt::object_table::HeldObject;
use crate::group::spe::LogicalSpeState;

/// Each id from the first object id to 27 that the 4.93 boot state holds.
fn boot_held_ids() -> Vec<u64> {
    let ports = boot_ports();
    let spes = boot_spes();
    let held: Vec<u64> = (3..28)
        .filter(|&id| {
            ports.port(id).is_some() || ports.outlet(id).is_some() || spes.spe(id).is_some()
        })
        .collect();
    held
}

#[test]
fn the_boot_state_holds_every_id_from_3_to_27_and_the_call_for_interrupt_10_gets_28() {
    let held = boot_held_ids();
    assert_eq!(held, (3..28).collect::<Vec<u64>>());
    let r = request(10);
    assert_eq!(
        construct_outlet(&r, Some("4.93"), table(&boot_ports(), &boot_spes())),
        constructed(28)
    );
}

#[test]
fn a_free_port_spe_or_outlet_id_below_the_captured_id_is_a_refusal() {
    let held = boot_held_ids();
    assert_eq!(held.len(), 25);
    let r = request(10);
    for free in held {
        let mut ports = EventReceivePortState::default();
        let all = boot_ports();
        for (&id, port) in all.ports() {
            if id != free {
                ports.construct(*port);
            }
        }
        for (&id, outlet) in all.outlets() {
            if id != free {
                ports.construct_outlet(*outlet);
            }
        }
        let spes = if boot_spes().spe(free).is_some() {
            LogicalSpeState::default()
        } else {
            boot_spes()
        };
        assert_eq!(
            construct_outlet(&r, Some("4.93"), table(&ports, &spes)),
            refused(&r, LOWER_FREE),
            "id {free} free"
        );
    }
}

#[test]
fn ids_0_and_1_are_taken_as_held_and_id_2_is_the_boot_address_space() {
    let ports = boot_ports();
    let spes = boot_spes();
    let objects = table(&ports, &spes);
    assert!(!objects.holds(0) && !objects.holds(1));
    assert_eq!(objects.held("4.93", 2), Some(HeldObject::AddressSpace));
    let r = request(10);
    assert_eq!(construct_outlet(&r, Some("4.93"), objects), constructed(28));
}
