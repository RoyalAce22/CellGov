use super::*;
use crate::group::spe::id_checks::{assert_spe_type_refused, hold_type_0_spes, type_0_calls};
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

/// The kernel's call for the class `class` of `spe_id`, at the 4.93
/// kernel's `sc` of hypercall 67
/// [OFW-4.93 lv2_kernel a:0x8000000000034CA8-0x8000000000034CBC].
fn request(spe_id: u64, class: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: GET_SPE_INTERRUPT_STATUS,
        inputs: [spe_id, class, 0, 0, 0, 0, 0, 0],
        pc: 0x8000_0000_0003_4cbc,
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

fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: GET_SPE_INTERRUPT_STATUS,
        unit: r.unit,
        pc: r.pc,
        what,
    })
}

#[test]
fn an_spe_that_no_call_enabled_answers_status_0_for_each_class_and_changes_no_state() {
    // Without the active bit of +184, the method stores 0 in the r4 slot and
    // returns 0 [OFW-4.93 lv1 a:0x2FA46C-0x2FA48C]
    // [OFW-4.93 lv1 a:0x2FA4C4-0x2FA4E4].
    let mut hv = held();
    let before = hv.clone();
    for id in [boot_spe().id, type_0_calls()[0].id] {
        for class in 0..3 {
            let d = hv.dispatch(&request(id, class));
            let HypercallDisposition::Answered(answer) = &d else {
                panic!("SPE {id} class {class}: {d:?}");
            };
            assert_eq!(answer.r3, 0, "SPE {id} class {class}");
            assert_eq!(answer.outputs(), Some([0; 7]), "SPE {id} class {class}");
            assert!(answer.changes.is_empty(), "SPE {id} class {class}");
            assert!(answer.effects.is_empty(), "SPE {id} class {class}");
        }
    }
    assert_eq!(hv, before);
}

#[test]
fn an_enabled_spe_is_refused_for_each_class_and_no_other_spe_is() {
    // The enable method gives +184 the bit [OFW-4.93 lv1 a:0x2FBC98-0x2FBCAC],
    // so lv1 reads the physical SPU's register
    // [OFW-4.93 lv1 a:0x2FA490-0x2FA4C0] [OFW-4.93 lv1 a:0x2FFD68-0x2FFD84].
    let mut hv = held();
    let calls = type_0_calls();
    let enabled = EnabledSpe {
        spe: calls[1].id,
        spu: 1,
    };
    hv.apply_change_unchecked(SpeChange::Enabled(enabled).into());
    for class in 0..3 {
        let r = request(calls[1].id, class);
        assert_eq!(
            hv.dispatch(&r),
            refused(
                &r,
                "an SPE interrupt status call on an enabled SPE, whose physical SPU's status CellGov does not hold"
            ),
            "class {class}"
        );
        assert_eq!(
            hv.dispatch(&request(calls[0].id, class)),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(0, [0])),
            "class {class}"
        );
    }
}

#[test]
fn a_call_that_lv1_fails_is_refused_with_the_class_checked_first() {
    // lv1 compares the class with 2 before it reads r3
    // [OFW-4.93 lv1 a:0x2FE974] [OFW-4.93 lv1 a:0x2FE9A0].
    let class_what =
        "an SPE interrupt status call for a class above 2, whose r4 lv1 leaves as a stack value";
    let id_what = "an SPE interrupt status call on an spe id that names no SPE CellGov holds";
    let (spe, outlet) = (boot_spe().id, boot_spe().outlets[0]);
    let mut hv = held();
    let rows = [
        (spe, 3, class_what),
        (spe, 1 << 32, class_what),
        (spe, u64::MAX, class_what),
        (outlet, 3, class_what),
        (outlet, 0, id_what),
        (spe + 100, 2, id_what),
        (u64::MAX, 1, id_what),
    ];
    for (id, class, what) in rows {
        let r = request(id, class);
        assert_eq!(
            hv.dispatch(&r),
            refused(&r, what),
            "id {id} class {class:#x}"
        );
    }
}

#[test]
fn an_spe_of_a_type_with_no_read_flags_is_refused() {
    assert_spe_type_refused(
        held,
        |id| request(id, 0),
        3,
        "an SPE interrupt status call on an SPE whose type's +184 doubleword no read gives",
    );
}

#[test]
fn a_firmware_whose_handler_is_not_read_is_refused() {
    let what = "an SPE interrupt status call at a firmware whose lv1 handler is not read";
    let hv = held();
    for r in [request(boot_spe().id, 0), request(boot_spe().id, 3)] {
        for firmware in [None, Some("4.92"), Some("3.55")] {
            assert_eq!(
                interrupt_status(&r, firmware, hv.groups().spe()),
                refused(&r, what),
                "{firmware:?} class {}",
                r.r(4)
            );
        }
    }
}
