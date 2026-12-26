use super::*;
use crate::group::spe::id_checks::{
    assert_non_spe_ids_get_no_entry, assert_spe_type_refused, assert_unheld_id_refused,
    hold_type_0_spes, type_0_calls,
};
use crate::group::spe::{EnabledSpe, LogicalSpe, SpeChange};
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

/// The 4.93 kernel's call for the SPE `spe_id`
/// [OFW-4.93 lv2_kernel a:0x800000000004EE88-0x800000000004EE98]. r4 to
/// r10 hold values that lv1 does not read.
fn request(spe_id: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: DISABLE_SPE_EXECUTION_LOCKED,
        inputs: [spe_id, 1, 2, 3, 4, 5, 6, u64::MAX],
        pc: 0x8000_0000_0004_ee98,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(63_190),
        time_base: 0,
    }
}

/// A hypervisor at 4.93 that holds the boot SPE with its outlets, each
/// boot object below them, and the kernel's six type 0 SPEs.
fn held() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let top = boot_spe().outlets.into_iter().max().expect("an outlet");
    hv.hold_boot_objects_below(boot_spe().id.max(top) + 1);
    hold_type_0_spes(&mut hv);
    hv
}

#[test]
fn each_held_spe_gets_the_r3_of_its_type_and_no_state_changes() {
    // The worker takes only the +192 value of type 1
    // [OFW-4.93 lv1 a:0x31C06C-0x31C07C], and the method returns
    // `LV1_WRONG_STATE` for the +184 value of a new type 1 SPE
    // [OFW-4.93 lv1 a:0x317004-0x317010] [OFW-4.93 lv1 a:0x317360-0x317388].
    let mut hv = held();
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
        ("the type 1 SPE", boot_spe().id, 0x1_FFFF_FFF5),
        ("a type 0 SPE", type_0, 0x1_FFFF_FFFA),
        ("an enabled type 0 SPE", enabled, 0x1_FFFF_FFFA),
        ("a type 2 SPE", type_2, 0x1_FFFF_FFFA),
    ];
    for (row, id, r3) in rows {
        let before = hv.clone();
        assert_eq!(
            hv.dispatch(&request(id)),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [])),
            "{row}"
        );
        assert_eq!(hv, before, "{row}");
    }
}

#[test]
fn an_id_of_no_spe_and_an_spe_of_an_unknown_type_get_the_answers_of_the_id_checks() {
    assert_non_spe_ids_get_no_entry(held, request, true);
    // The class doubleword at +48 of the logical PPE is not the SPE class
    // [OFW-4.93 lv1 a:0x31BFC4-0x31BFE0].
    let mut hv = held();
    let before = hv.clone();
    let ppe_id = game_os_logical_ppe_id("4.93").expect("the logical PPE id");
    assert_eq!(
        hv.dispatch(&request(ppe_id)),
        HypercallDisposition::Answered(HypercallAnswer::lv1_status(0x1_FFFF_FFFA, [])),
        "the logical PPE: id {ppe_id}"
    );
    assert_eq!(hv, before, "the logical PPE: id {ppe_id}");
    assert_unheld_id_refused(
        held,
        request,
        "an SPE execution disable whose spe id names no object CellGov holds",
    );
    assert_spe_type_refused(
        held,
        request,
        3,
        "an SPE execution disable on an SPE whose type's +192 doubleword no read gives",
    );
}

#[test]
fn another_object_than_a_type_1_spe_before_any_type_1_construct_is_refused() {
    // The worker tests a flag of a global object before its lookup
    // [OFW-4.93 lv1 a:0x31BEA4-0x31BEB4].
    let what = "an SPE execution disable on an object other than a type 1 SPE before any type 1 construct answer, so the worker's flag check is not known to pass";
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.hold_boot_address_space();
    hold_type_0_spes(&mut hv);
    let vas_id = game_os_boot_vas_id("4.93").expect("the boot vas id");
    let rows = [
        ("the address space", vas_id),
        ("a type 0 SPE", type_0_calls()[0].id),
    ];
    for (row, id) in rows {
        let r = request(id);
        assert_eq!(hv.dispatch(&r), refuse(&r, what), "{row}");
    }
}

#[test]
fn a_firmware_whose_handler_is_not_read_is_refused() {
    let hv = held();
    let groups = hv.groups();
    let table = ObjectTable {
        ports: groups.interrupt().ports(),
        spes: groups.spe().spes(),
        spaces: groups.memory().spaces(),
    };
    let r = request(boot_spe().id);
    for firmware in [None, Some("4.92"), Some("3.55")] {
        assert_eq!(
            disable_execution(&r, firmware, &table, groups.spe().enabled().requests()),
            refuse(
                &r,
                "an SPE execution disable at a firmware whose lv1 handler is not read"
            ),
            "{firmware:?}"
        );
    }
}
