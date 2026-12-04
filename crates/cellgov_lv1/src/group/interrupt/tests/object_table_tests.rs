use super::support::{boot_objects_below, boot_space_and_ports, BootObjects};
use super::*;
use crate::group::interrupt::event_port::EventReceivePort;
use cellgov_ps3_abi::lv1::spe::GAME_OS_SPE_CALLS;
use cellgov_ps3_abi::lv1::uart::GAME_OS_VIRTUAL_UART_IRQ_CALLS;

/// The id of the 4.93 kernel's network port call, which the capture
/// [`cellgov_ps3_abi::lv1::event_port::NETWORK_PORT_CAPTURE`] reads. The
/// boot holds the boot vas id and every id from 3 to 18 before it gives
/// this id.
const NETWORK_PORT: u64 = 19;

/// The vas id that the console capture `tests/micro/lv2/lv2_vas_boot_record`
/// reads from the 4.93 kernel's record of its boot address space.
const BOOT_VAS_ID: u64 = 2;

#[test]
fn the_boot_objects_below_the_network_port_hold_the_boot_vas_id_and_every_id_from_3_to_18() {
    let boot = boot_objects_below(NETWORK_PORT);
    let held: Vec<u64> = (0..32).filter(|&id| boot.table().holds(id)).collect();
    assert_eq!(
        held,
        [BOOT_VAS_ID]
            .into_iter()
            .chain(3..NETWORK_PORT)
            .collect::<Vec<u64>>()
    );
    assert_eq!(boot.table().check_captured("4.93", NETWORK_PORT), Ok(()));
}

#[test]
fn each_free_id_from_3_below_the_captured_id_is_a_lower_free_refusal() {
    let boot = boot_objects_below(NETWORK_PORT);
    let ids: Vec<u64> = (3..NETWORK_PORT).collect();
    assert_eq!(ids.len(), 16);
    for free in ids {
        let mut objects = BootObjects {
            spaces: boot.spaces.clone(),
            ..BootObjects::default()
        };
        for (&id, port) in boot.ports.ports() {
            if id != free {
                objects.ports.construct(*port);
            }
        }
        for (&id, outlet) in boot.ports.outlets() {
            if id != free {
                objects.ports.construct_outlet(*outlet);
            }
        }
        if boot.spes.spe(free).is_none() {
            objects.spes = boot.spes.clone();
        }
        assert_eq!(
            objects.table().check_captured("4.93", NETWORK_PORT),
            Err(CapturedIdRefusal::LowerFree),
            "id {free} free"
        );
    }
}

#[test]
fn ids_below_the_first_port_id_other_than_the_boot_vas_id_and_the_unnamed_ids_count_as_held() {
    let boot = boot_objects_below(26);
    assert!(!boot.table().holds(26) && !boot.table().holds(27));
    assert_eq!(boot.table().check_captured("4.93", 28), Ok(()));
    let boot_space = boot_objects_below(3);
    assert_eq!(boot_space.table().check_captured("4.93", 3), Ok(()));
}

#[test]
fn an_id_that_a_port_an_outlet_or_a_logical_spe_holds_is_a_held_refusal() {
    let mut port = BootObjects::default();
    port.ports.construct(EventReceivePort::new(3));
    let mut outlet = BootObjects::default();
    outlet.ports.construct_outlet(EventReceivePort::new(3));
    let spe_id = GAME_OS_SPE_CALLS[0].calls[0].id;
    let spe = boot_objects_below(spe_id + 1);
    assert!(spe.spes.spe(spe_id).is_some());
    assert_eq!(
        port.table().check_captured("4.93", 3),
        Err(CapturedIdRefusal::Held)
    );
    assert_eq!(
        outlet.table().check_captured("4.93", 3),
        Err(CapturedIdRefusal::Held)
    );
    assert_eq!(
        spe.table().check_captured("4.93", spe_id),
        Err(CapturedIdRefusal::Held)
    );
}

#[test]
fn the_boot_state_holds_an_object_only_when_its_id_is_below_the_bound() {
    let spe = GAME_OS_SPE_CALLS[0].calls[0];
    let uart = GAME_OS_VIRTUAL_UART_IRQ_CALLS[0].outlet;
    let ids: Vec<u64> = [spe.id]
        .into_iter()
        .chain(spe.outlets)
        .chain([uart])
        .collect();
    assert_eq!(ids.len(), 5);
    for id in ids {
        assert!(
            !boot_objects_below(id).table().holds(id),
            "id {id} at its own bound"
        );
        assert!(
            boot_objects_below(id + 1).table().holds(id),
            "id {id} one below the bound"
        );
    }
}

#[test]
fn a_firmware_with_no_held_id_source_is_a_refusal() {
    let empty = EventReceivePortState::default();
    for firmware in ["4.92", "3.70", ""] {
        assert_eq!(
            boot_space_and_ports(&empty).check_captured(firmware, 3),
            Err(CapturedIdRefusal::NoHeldIdSource),
            "{firmware}"
        );
    }
}
