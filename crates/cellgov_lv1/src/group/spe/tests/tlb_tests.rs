use super::*;
use crate::group::spe::id_checks::{
    assert_non_spe_ids_get_no_entry, assert_spe_type_refused, assert_unheld_id_refused,
    hold_type_0_spes, rebuild_boot_spe, type_0_calls,
};
use crate::group::spe::{EnabledSpe, SpeChange};
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_call, GameOsSpeCall};
use cellgov_time::GuestTicks;

/// The 4.93 kernel's boot SPE construct
/// [OFW-4.93 lv2_kernel a:0x800000000004f188], with the ids that the
/// capture `lv2_logical_spe_object` reads.
fn boot_spe() -> &'static GameOsSpeCall {
    game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot SPE's ids")
}

/// The 4.93 kernel's call for the SPE `spe_id`
/// [OFW-4.93 lv2_kernel a:0x800000000003550C-0x800000000003551C]. r4 to
/// r10 hold values that lv1 does not read.
fn request(spe_id: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: INVALIDATE_SPE_TLB,
        inputs: [spe_id, 1, 2, 3, 4, 5, 6, u64::MAX],
        pc: 0x8000_0000_0003_551c,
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
fn each_held_spe_gets_the_r3_of_its_type_and_enable_state_and_no_state_changes() {
    // The +192 test of the handler [OFW-4.93 lv1 a:0x2FDC1C-0x2FDC2C] and
    // the physical SPU test of the method [OFW-4.93 lv1 a:0x2FA5BC-0x2FA5D8].
    let calls = type_0_calls();
    let rows = [
        ("a type 1 SPE", boot_spe().id, 1, 0x1_FFFF_FFFA),
        ("a type 2 SPE", boot_spe().id, 2, 0x1_FFFF_FFFA),
        ("a type 0 SPE not enabled", calls[0].id, 1, 0x1_FFFF_FFF5),
        ("an enabled type 0 SPE", calls[1].id, 1, 0),
    ];
    for (row, id, boot_type, r3) in rows {
        let mut hv = held();
        rebuild_boot_spe(&mut hv, boot_type);
        let enabled = EnabledSpe {
            spe: calls[1].id,
            spu: 1,
        };
        hv.apply_change_unchecked(SpeChange::Enabled(enabled).into());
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
    assert_unheld_id_refused(
        held,
        request,
        "an SPE TLB invalidate whose spe id names no object CellGov holds",
    );
    assert_spe_type_refused(
        held,
        request,
        3,
        "an SPE TLB invalidate on an SPE whose type's +192 doubleword no read gives",
    );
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
    let r = request(type_0_calls()[0].id);
    for firmware in [None, Some("4.92"), Some("3.55")] {
        assert_eq!(
            invalidate_tlb(&r, firmware, &table, groups.spe().enabled()),
            refuse(
                &r,
                "an SPE TLB invalidate at a firmware whose lv1 handler is not read"
            ),
            "{firmware:?}"
        );
    }
}
