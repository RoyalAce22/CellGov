use super::tests::{boot_ports, boot_spes, constructed, refused, request, table, LOWER_FREE};
use super::*;
use crate::group::interrupt::event_port::EventReceivePortState;
use crate::group::spe::LogicalSpeState;
use cellgov_ps3_abi::lv1::io_irq_outlet::GAME_OS_IO_IRQ_OUTLETS;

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
fn the_boot_state_holds_every_id_from_3_to_25_and_the_call_for_interrupt_10_gets_28() {
    let held = boot_held_ids();
    assert_eq!(held, (3..26).collect::<Vec<u64>>());
    let r = request(10);
    assert_eq!(
        construct_outlet(&r, Some("4.93"), table(&boot_ports(), &boot_spes())),
        constructed(28)
    );
}

#[test]
fn a_free_port_spe_or_outlet_id_below_the_captured_id_is_a_refusal() {
    let held = boot_held_ids();
    assert_eq!(held.len(), 23);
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
fn ids_0_and_1_and_the_unnamed_ids_26_and_27_are_taken_as_held_and_id_2_is_the_boot_address_space()
{
    let ports = boot_ports();
    let spes = boot_spes();
    for id in [0, 1, 2, 26, 27] {
        assert!(ports.port(id).is_none() && ports.outlet(id).is_none() && spes.spe(id).is_none());
    }
    let objects = table(&ports, &spes);
    assert!(objects.holds(2));
    for id in [0, 1, 26, 27] {
        assert!(!objects.holds(id), "id {id}");
    }
    let calls = GAME_OS_IO_IRQ_OUTLETS
        .iter()
        .find(|calls| calls.firmware == "4.93")
        .expect("the 4.93 rows");
    assert_eq!(calls.first_object_id, 3);
    assert_eq!(calls.unnamed_held_ids, &[26, 27]);
    let r = request(10);
    assert_eq!(
        construct_outlet(&r, Some("4.93"), table(&ports, &spes)),
        constructed(28)
    );
}
