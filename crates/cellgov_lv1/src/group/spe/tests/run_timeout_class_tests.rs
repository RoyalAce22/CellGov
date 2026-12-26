use super::*;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::id_checks::{hold_type_0_spes, type_0_calls};
use crate::group::spe::{EnabledSpe, LogicalSpe};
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
fn an_spe_of_type_0_or_2_gets_no_entry_and_keeps_the_state() {
    // The type 0 worker gives +192 the value 0x0001000000000000
    // [OFW-4.93 lv1 a:0x2FB7B8-0x2FB7D8] and the type 2 worker
    // 0x0003000000000000 [OFW-4.93 lv1 a:0x318750-0x318770]. The timeout
    // worker takes only 0x0002000000000000
    // [OFW-4.93 lv1 a:0x31BCFC-0x31BD0C].
    let mut hv = held();
    hold_type_0_spes(&mut hv);
    let [type_0, enabled, type_2] = [0, 1, 2].map(|index| type_0_calls()[index].id);
    let change = SpeChange::Enabled(EnabledSpe {
        spe: enabled,
        spu: 1,
    });
    hv.apply_change_unchecked(change.into());
    let spe = *hv.groups().spe().spes().spe(type_2).expect("the SPE");
    let spe = LogicalSpe { spe_type: 2, ..spe };
    hv.apply_change_unchecked(SpeChange::Constructed(spe).into());
    let rows = [
        ("type 0", type_0),
        ("type 0, enabled", enabled),
        ("type 2", type_2),
    ];
    for (row, id) in rows {
        let before = hv.clone();
        assert_eq!(hv.dispatch(&request(id, 1_000)), no_entry(), "{row}");
        assert_eq!(hv, before, "{row}");
    }
}

#[test]
fn another_object_than_a_type_1_spe_before_any_type_1_construct_is_refused() {
    // lv1's worker runs a partition check and tests a flag of a global
    // object before its lookup [OFW-4.93 lv1 a:0x31BB10-0x31BB40]. The
    // construct reaches the type 0 worker with no test of either
    // [OFW-4.93 lv1 a:0x31A680-0x31A698] [OFW-4.93 lv1 a:0x31A794-0x31A7EC].
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.hold_boot_address_space();
    assert!(hv.groups().spe().spes().spes().is_empty());
    let vas_id = game_os_boot_vas_id("4.93").expect("the boot vas id");
    let type_0 = type_0_calls()[0].id;
    let what = "an SPE run timeout call on an object other than a type 1 SPE before any type 1 construct answer, so the worker's flag check is not known to pass";
    let r = request(vas_id, 1_000);
    assert_eq!(hv.dispatch(&r), refuse(&r, what), "no SPE");
    hold_type_0_spes(&mut hv);
    for (row, id) in [
        ("the address space beside type 0 SPEs", vas_id),
        ("a type 0 SPE", type_0),
    ] {
        let r = request(id, 1_000);
        assert_eq!(hv.dispatch(&r), refuse(&r, what), "{row}");
    }
}

#[test]
fn another_class_after_the_only_spe_was_destructed_gets_no_entry() {
    // A destruct removes the SPE, but the earlier type 1 construct answer
    // still shows that the worker's flag check passes
    // [OFW-4.93 lv1 a:0x31BB30-0x31BB40]. An object of another class then
    // gets its no-entry answer when CellGov holds no SPE.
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
