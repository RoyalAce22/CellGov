use super::*;
use crate::group::spe::{id_checks, EnabledSpe, SpeChange};
use crate::{answered_numbers, Hypervisor};
use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_call, GameOsSpeCall};
use cellgov_time::GuestTicks;

/// The 4.93 kernel's boot SPE construct
/// [OFW-4.93 lv2_kernel a:0x800000000004f188], with the ids that the
/// capture `lv2_logical_spe_object` reads.
fn boot_spe() -> &'static GameOsSpeCall {
    game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot SPE's ids")
}

/// The kernel's call for the class `class` of `spe_id` with the mask
/// `mask`, at the 4.93 kernel's `sc` of hypercall 66, whose stub sets r6
/// to 0 [OFW-4.93 lv2_kernel a:0x8000000000034C80-0x8000000000034C94].
pub(super) fn request(spe_id: u64, class: u64, mask: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: CLEAR_SPE_INTERRUPT_STATUS,
        inputs: [spe_id, class, mask, 0, 0, 0, 0, 0],
        pc: 0x8000_0000_0003_4c94,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(63_190),
        time_base: 0,
    }
}

/// A hypervisor at 4.93 that holds the boot SPE, its outlets, and each
/// boot object below them.
pub(super) fn held() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let top = boot_spe().outlets.into_iter().max().expect("an outlet");
    hv.hold_boot_objects_below(boot_spe().id.max(top) + 1);
    hv
}

fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: CLEAR_SPE_INTERRUPT_STATUS,
        unit: r.unit,
        pc: r.pc,
        what,
    })
}

fn answered(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// lv1's method returns 0 [OFW-4.93 lv1 a:0x2FA314-0x2FA324] without a
/// store when +184 lacks its bit [OFW-4.93 lv1 a:0x2FA2C0-0x2FA2D8].
#[test]
fn a_held_type_1_spe_answers_0_with_r4_to_r10_cleared_and_no_change_for_each_class() {
    let mut hv = held();
    let before = hv.clone();
    for class in 0..3 {
        for mask in [0, 1, u64::MAX] {
            let d = hv.dispatch(&request(boot_spe().id, class, mask));
            let HypercallDisposition::Answered(answer) = &d else {
                panic!("class {class} mask {mask:#x}: {d:?}");
            };
            assert_eq!(answer.r3, 0, "class {class} mask {mask:#x}");
            assert_eq!(answer.outputs(), Some([0; 7]));
            assert!(answer.changes.is_empty(), "class {class} mask {mask:#x}");
            assert!(answer.effects.is_empty(), "class {class} mask {mask:#x}");
        }
    }
    assert_eq!(hv, before);
}

#[test]
fn a_class_above_2_answers_illegal_parameter_value_whatever_r3_names() {
    // lv1 compares the class with 2 before reading r3, so all listed classes are illegal.
    // [OFW-4.93 lv1 a:0x2FDFC8] [OFW-4.93 lv1 a:0x2FDFFC]
    // [OFW-4.93 lv1 a:0x2FE194-0x2FE1A4].
    let mut hv = held();
    let before = hv.clone();
    let ids = [
        boot_spe().id,
        boot_spe().outlets[0],
        boot_spe().id + 100,
        u64::MAX,
    ];
    for id in ids {
        for class in [3, 4, 1 << 32, u64::MAX] {
            assert_eq!(
                hv.dispatch(&request(id, class, 1)),
                answered(0x0000_0002_FFFF_FFEF),
                "id {id} class {class:#x}"
            );
        }
    }
    assert_eq!(hv, before);
}

#[test]
fn an_id_of_a_port_an_outlet_an_address_space_or_a_released_id_gets_no_entry() {
    // Each id fails the handler's object or class step
    // [OFW-4.93 lv1 a:0x2FE120-0x2FE134]; so does the id of an SPE that
    // hypercall 54 destroyed.
    for class in 0..3 {
        id_checks::assert_non_spe_ids_get_no_entry(held, |id| request(id, class, 1), true);
    }
}

#[test]
fn an_id_that_names_no_held_object_is_refused() {
    id_checks::assert_unheld_id_refused(
        held,
        |id| request(id, 0, 1),
        "an SPE interrupt status clear whose spe id names no object CellGov holds",
    );
}

#[test]
fn an_spe_of_a_type_with_no_read_flags_is_refused() {
    id_checks::assert_spe_type_refused(
        held,
        |id| request(id, 0, 1),
        3,
        "an SPE interrupt status clear on an SPE whose type's +184 doubleword no read gives",
    );
}

#[test]
fn an_enabled_type_0_spe_is_refused_and_one_that_is_not_enabled_answers_0() {
    // The enable method leaves +184 with the bit that the clear method
    // tests [OFW-4.93 lv1 a:0x2FBC98-0x2FBCAC] [OFW-4.93 lv1 a:0x2FA2C0-0x2FA2D8].
    let mut hv = held();
    id_checks::hold_type_0_spes(&mut hv);
    let calls = id_checks::type_0_calls();
    let enabled = EnabledSpe {
        spe: calls[1].id,
        spu: 1,
    };
    hv.apply_change_unchecked(SpeChange::Enabled(enabled).into());
    let before = hv.groups().clone();
    for class in 0..3 {
        assert_eq!(hv.dispatch(&request(calls[0].id, class, 1)), answered(0));
        let r = request(calls[1].id, class, 1);
        assert_eq!(
            hv.dispatch(&r),
            refused(
                &r,
                "an SPE interrupt status clear on an enabled SPE, whose physical SPU's status CellGov does not hold"
            ),
            "class {class}"
        );
    }
    assert_eq!(hv.groups(), &before);
}

#[test]
fn a_firmware_whose_handler_is_not_read_is_refused() {
    let what = "an SPE interrupt status clear at a firmware whose lv1 handler is not read";
    let hv = held();
    let state = PlugState {
        spaces: hv.address_spaces(),
        spes: hv.groups().spe().spes(),
        bitmaps: hv.irq_state_bitmaps(),
        ports: hv.event_receive_ports(),
        storage: &GuestMemory::new(0),
    };
    for r in [request(boot_spe().id, 0, 1), request(boot_spe().id, 3, 1)] {
        for firmware in [None, Some("4.92"), Some("3.55")] {
            assert_eq!(
                clear_status(&r, firmware, &state, hv.groups().spe().enabled()),
                refused(&r, what),
                "{firmware:?} class {}",
                r.r(4)
            );
        }
    }
}

#[test]
fn r5_to_r10_do_not_change_the_answer() {
    // The handler passes r3 to r6 to its worker
    // [OFW-4.93 lv1 a:0x2FE2A0-0x2FE2B0], and on this path the method reads
    // neither r5 nor r6; nothing reads r7 to r10.
    let mut hv = held();
    let mut r = request(boot_spe().id, 1, u64::MAX);
    r.inputs[3..].copy_from_slice(&[u64::MAX, 1, 2, 3, 1 << 63]);
    assert_eq!(hv.dispatch(&r), answered(0));
}

#[test]
fn the_hypervisor_dispatches_66_to_the_spe_group() {
    assert!(answered_numbers().contains(&CLEAR_SPE_INTERRUPT_STATUS));
}
