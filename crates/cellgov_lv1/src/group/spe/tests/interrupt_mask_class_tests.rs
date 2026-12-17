use super::*;
use crate::group::interrupt::InterruptChange;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::address_space::game_os_boot_vas_id;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_call, GameOsSpeCall};
use cellgov_time::GuestTicks;

/// The 4.93 kernel's boot SPE construct
/// [OFW-4.93 lv2_kernel a:0x800000000004f188], with the ids that the
/// capture `lv2_logical_spe_object` reads.
fn boot_spe() -> &'static GameOsSpeCall {
    game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot SPE's ids")
}

/// The kernel's call with `id`, `class` and `mask` in r3 to r5, where
/// the 4.93 kernel's call sets them
/// [OFW-4.93 lv2_kernel a:0x8000000000034c34-0x8000000000034c48].
fn request(id: u64, class: u64, mask: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: SET_SPE_INTERRUPT_MASK,
        inputs: [id, class, mask, 0, 0, 0, 0, 0],
        pc: 0x8000_0000_0003_4c48,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(63_312),
        time_base: 0,
    }
}

/// A hypervisor at 4.93 that holds the boot SPE, its outlets, and each
/// boot object below them.
fn held() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let top = boot_spe().outlets.into_iter().max().expect("an outlet");
    hv.hold_boot_objects_below(boot_spe().id.max(top) + 1);
    hv
}

/// lv1's worker fails the class step [OFW-4.93 lv1 a:0x2FE370-0x2FE494]
/// and returns `LV1_NO_ENTRY` marked for r3
/// [OFW-4.93 lv1 a:0x2FE498-0x2FE4A4]; the handler keeps the worker's r3
/// [OFW-4.93 lv1 a:0x2FE614] and writes no return slot
/// [OFW-4.93 lv1 a:0x2FE570-0x2FE694].
fn no_entry() -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(0x0000_0001_FFFF_FFFA, []))
}

#[test]
fn a_port_an_outlet_an_address_space_or_the_logical_ppe_gets_no_entry_and_keeps_the_state() {
    let mut hv = held();
    let port = *hv
        .event_receive_ports()
        .ports()
        .keys()
        .next()
        .expect("a boot port below the SPE");
    let vas_id = game_os_boot_vas_id("4.93").expect("the boot vas id");
    let ppe_id = game_os_logical_ppe_id("4.93").expect("the logical PPE id");
    let ids = [
        port,
        boot_spe().outlets[0],
        boot_spe().outlets[2],
        vas_id,
        ppe_id,
    ];
    assert_eq!(ids.len(), 5);
    for id in ids {
        assert!(hv.groups().spe().spes().spe(id).is_none(), "id {id}");
        let before = hv.clone();
        let d = hv.dispatch(&request(id, 1, u64::MAX));
        assert_eq!(d, no_entry(), "id {id}");
        let HypercallDisposition::Answered(answer) = &d else {
            panic!("{d:?}");
        };
        assert_eq!(answer.outputs(), Some([0; 7]), "id {id}");
        assert_eq!(hv, before, "id {id}");
    }
}

#[test]
fn a_released_id_gets_no_entry() {
    let mut hv = held();
    let port = *hv
        .event_receive_ports()
        .ports()
        .keys()
        .next()
        .expect("a boot port below the SPE");
    hv.apply_change_unchecked(InterruptChange::PortDestructed(port).into());
    assert!(hv.event_receive_ports().is_released(port));
    assert_eq!(hv.dispatch(&request(port, 0, 7)), no_entry());
}

#[test]
fn the_held_boot_spe_still_keeps_the_mask() {
    let mut hv = held();
    let d = hv.dispatch(&request(boot_spe().id, 1, 7));
    let HypercallDisposition::Answered(answer) = &d else {
        panic!("{d:?}");
    };
    assert_eq!(answer.r3, 0);
    assert_eq!(
        answer.changes,
        vec![SpeChange::InterruptMaskSet(InterruptMask {
            spe: boot_spe().id,
            class: 1,
            mask: 7,
        })
        .into()]
    );
}
