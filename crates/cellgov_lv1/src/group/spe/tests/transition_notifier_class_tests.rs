use super::*;
use crate::group::interrupt::InterruptChange;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::address_space::game_os_boot_vas_id;
use cellgov_ps3_abi::lv1::event_port::game_os_port_id;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_call, GameOsSpeCall};
use cellgov_time::GuestTicks;

/// The 4.93 kernel's boot SPE construct
/// [OFW-4.93 lv2_kernel a:0x800000000004f188], with the ids that the
/// capture `lv2_logical_spe_object` reads.
fn boot_spe() -> &'static GameOsSpeCall {
    game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot SPE's ids")
}

/// The port id of the kernel's boot SPE port call
/// [OFW-4.93 lv2_kernel a:0x800000000004f218].
fn boot_port_id() -> u64 {
    game_os_port_id("4.93", 0, 0x8000_0000_0004_f218).expect("the boot SPE's port id")
}

/// The kernel's call with `spe_id`, `mask` and `port` in r3 to r5, where
/// the 4.93 kernel's boot call sets them
/// [OFW-4.93 lv2_kernel a:0x800000000004f228-0x800000000004f238].
fn request(spe_id: u64, mask: u64, port: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: SET_SPE_TRANSITION_NOTIFIER,
        inputs: [spe_id, mask, port, 0, 0, 0, 0, 0],
        pc: 0x8000_0000_0004_f238,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(63_185),
        time_base: 0,
    }
}

/// A hypervisor at 4.93 that holds the boot SPE, its outlets, its port,
/// and each boot object below them.
fn held() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let top = boot_spe().outlets.into_iter().max().expect("an outlet");
    hv.hold_boot_objects_below(boot_spe().id.max(top).max(boot_port_id()) + 1);
    assert!(hv.event_receive_ports().port(boot_port_id()).is_some());
    hv
}

/// lv1's worker fails a check of its lookup and returns `LV1_NO_ENTRY`
/// marked for r3 [OFW-4.93 lv1 a:0x2FCBE4-0x2FCBF0] or for r5
/// [OFW-4.93 lv1 a:0x2FCD78-0x2FCD88]. An irq outlet passes the class
/// check for r5 and fails the +136 check
/// [OFW-4.93 lv1 a:0x2FCE28-0x2FCE34]. The handler writes no return slot
/// [OFW-4.93 lv1 a:0x2FD070].
fn no_entry(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// A boot port that the boot SPE's notifier does not name.
fn other_port(hv: &Hypervisor) -> u64 {
    *hv.event_receive_ports()
        .ports()
        .keys()
        .find(|&&port| port != boot_port_id())
        .expect("a boot port below the SPE's port")
}

#[test]
fn an_spe_id_of_another_class_gets_no_entry_for_r3_whatever_r5() {
    let mut hv = held();
    let vas_id = game_os_boot_vas_id("4.93").expect("the boot vas id");
    let ppe_id = game_os_logical_ppe_id("4.93").expect("the logical PPE id");
    let ids = [
        boot_port_id(),
        boot_spe().outlets[0],
        boot_spe().outlets[2],
        vas_id,
        ppe_id,
    ];
    assert_eq!(ids.len(), 5);
    for id in ids {
        assert!(hv.groups().spe().spes().spe(id).is_none(), "id {id}");
        for port in [0, boot_port_id()] {
            let before = hv.clone();
            let d = hv.dispatch(&request(id, 1, port));
            assert_eq!(d, no_entry(0x0000_0001_FFFF_FFFA), "id {id}, port {port}");
            let HypercallDisposition::Answered(answer) = &d else {
                panic!("{d:?}");
            };
            assert_eq!(answer.outputs(), Some([0; 7]), "id {id}");
            assert_eq!(hv, before, "id {id}, port {port}");
        }
    }
}

#[test]
fn a_released_spe_id_gets_no_entry_for_r3() {
    let mut hv = held();
    let port = other_port(&hv);
    hv.apply_change_unchecked(InterruptChange::PortDestructed(port).into());
    assert!(hv.event_receive_ports().is_released(port));
    assert_eq!(
        hv.dispatch(&request(port, 1, boot_port_id())),
        no_entry(0x0000_0001_FFFF_FFFA)
    );
}

#[test]
fn a_port_id_of_another_class_gets_no_entry_for_r5_and_keeps_the_notifier() {
    // The mask u64::MAX would fail the method's mask check, which comes
    // after the port's class check [OFW-4.93 lv1 a:0x2FA4FC-0x2FA52C].
    let mut hv = held();
    let vas_id = game_os_boot_vas_id("4.93").expect("the boot vas id");
    let ppe_id = game_os_logical_ppe_id("4.93").expect("the logical PPE id");
    let ids = [
        boot_spe().id,
        boot_spe().outlets[0],
        boot_spe().outlets[2],
        vas_id,
        ppe_id,
    ];
    assert_eq!(ids.len(), 5);
    for port in ids {
        assert!(hv.event_receive_ports().port(port).is_none(), "port {port}");
        for mask in [1, u64::MAX] {
            let before = hv.clone();
            let d = hv.dispatch(&request(boot_spe().id, mask, port));
            assert_eq!(
                d,
                no_entry(0x0000_0004_FFFF_FFFA),
                "port {port}, mask {mask:#x}"
            );
            assert_eq!(hv, before, "port {port}, mask {mask:#x}");
        }
    }
}

#[test]
fn a_released_port_id_gets_no_entry_for_r5() {
    let mut hv = held();
    let port = other_port(&hv);
    hv.apply_change_unchecked(InterruptChange::PortDestructed(port).into());
    assert!(hv.event_receive_ports().is_released(port));
    assert_eq!(
        hv.dispatch(&request(boot_spe().id, 1, port)),
        no_entry(0x0000_0004_FFFF_FFFA)
    );
}

#[test]
fn the_held_boot_port_still_sets_the_notifier() {
    let mut hv = held();
    let d = hv.dispatch(&request(boot_spe().id, 1, boot_port_id()));
    let HypercallDisposition::Answered(answer) = &d else {
        panic!("{d:?}");
    };
    assert_eq!(answer.r3, 0);
    assert_eq!(
        answer.changes,
        vec![SpeChange::NotifierSet(TransitionNotifier {
            spe: boot_spe().id,
            port: boot_port_id(),
            mask: 1,
        })
        .into()]
    );
}
