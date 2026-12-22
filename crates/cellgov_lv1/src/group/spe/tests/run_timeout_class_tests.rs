use super::*;
use crate::group::interrupt::InterruptChange;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::address_space::game_os_boot_vas_id;
use cellgov_ps3_abi::lv1::call::LOGICAL_SPU_SET_RUN_TIMEOUT;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_call, GameOsSpeCall};
use cellgov_time::GuestTicks;

/// The 4.93 kernel's boot SPE construct
/// [OFW-4.93 lv2_kernel a:0x800000000004f188], with the ids that the
/// capture `lv2_logical_spe_object` reads.
fn boot_spe() -> &'static GameOsSpeCall {
    game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot SPE's ids")
}

fn request(id: u64, limit: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: LOGICAL_SPU_SET_RUN_TIMEOUT,
        inputs: [id, limit, 0, 0, 0, 0, 0, 0],
        pc: 0,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(0),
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

/// lv1's worker fails the class step [OFW-4.93 lv1 a:0x31BC50-0x31BC5C]
/// and returns `LV1_NO_ENTRY` marked for r3
/// [OFW-4.93 lv1 a:0x31BC60-0x31BC6C]; the handler writes no return slot
/// [OFW-4.93 lv1 a:0x31BD54-0x31BE50].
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
    let ids = [port, boot_spe().outlets[1], vas_id, ppe_id];
    assert_eq!(ids.len(), 4);
    for id in ids {
        assert!(hv.groups().spe().spes().spe(id).is_none(), "id {id}");
        let before = hv.clone();
        let d = hv.dispatch(&request(id, 1_000));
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
    let outlet = boot_spe().outlets[0];
    hv.apply_change_unchecked(InterruptChange::OutletDestructed(outlet).into());
    assert!(hv.event_receive_ports().is_released(outlet));
    assert_eq!(hv.dispatch(&request(outlet, 1_000)), no_entry());
}

#[test]
fn another_class_before_any_spe_construct_is_refused() {
    // lv1's worker tests a flag of a global object before its lookup
    // [OFW-4.93 lv1 a:0x31BB30-0x31BB40], and only an SPE construct answer
    // shows that the flag is set.
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.hold_boot_address_space();
    assert!(hv.groups().spe().spes().spes().is_empty());
    let vas_id = game_os_boot_vas_id("4.93").expect("the boot vas id");
    let r = request(vas_id, 1_000);
    let what = "an SPE run timeout call on an object of another class before any SPE construct answer, so the worker's flag check is not known to pass";
    assert_eq!(hv.dispatch(&r), refuse(&r, what));
}

#[test]
fn another_class_after_the_only_spe_was_destructed_gets_no_entry() {
    // A destruct removes the SPE but not the fact that a construct answer
    // passed the worker's flag check [OFW-4.93 lv1 a:0x31BB30-0x31BB40], so
    // another class gets its no-entry answer once no SPE is held.
    let mut hv = held();
    hv.apply_change_unchecked(SpeChange::Destructed(boot_spe().id).into());
    assert!(hv.groups().spe().spes().spes().is_empty());
    assert!(hv
        .groups()
        .spe()
        .spes()
        .destroyed()
        .contains_key(&boot_spe().id));
    let vas_id = game_os_boot_vas_id("4.93").expect("the boot vas id");
    assert_eq!(hv.dispatch(&request(vas_id, 1_000)), no_entry());
}

#[test]
fn the_held_boot_spe_still_keeps_the_limit() {
    let mut hv = held();
    let d = hv.dispatch(&request(boot_spe().id, 1_000));
    let HypercallDisposition::Answered(answer) = &d else {
        panic!("{d:?}");
    };
    assert_eq!(answer.r3, 0);
    assert_eq!(
        answer.changes,
        vec![SpeChange::RunTimeoutSet(RunTimeout {
            spe: boot_spe().id,
            limit: 1_000,
        })
        .into()]
    );
}
