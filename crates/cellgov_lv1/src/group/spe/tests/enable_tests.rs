use super::*;
use crate::group::spe::id_checks;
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

/// The kernel's call with `spe_id` in r3 and the physical SPU's index `spu`
/// in r4, at the 4.93 kernel's `sc` of hypercall 207
/// [OFW-4.93 lv2_kernel a:0x8000000000035700-0x8000000000035710].
pub(super) fn request(spe_id: u64, spu: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: ENABLE_LOGICAL_SPE,
        inputs: [spe_id, spu, 0, 0, 0, 0, 0, 0],
        pc: 0x8000_0000_0003_5710,
        lr: 0,
        thread: Some(0),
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

pub(super) fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: ENABLE_LOGICAL_SPE,
        unit: r.unit,
        pc: r.pc,
        what: unmodelled(what),
    })
}

fn no_entry() -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(0x0000_0001_FFFF_FFFA, []))
}

#[test]
fn a_type_1_or_type_2_spe_answers_no_entry_marked_for_r3_with_r4_to_r10_cleared() {
    // lv1's handler fails the +192 step for a type 1 or type 2 SPE
    // [OFW-4.93 lv1 a:0x2FD63C-0x2FD64C] [OFW-4.93 lv1 a:0x2FA6B4] and returns
    // `LV1_NO_ENTRY` marked for r3 [OFW-4.93 lv1 a:0x2FD548-0x2FD554].
    for spe_type in [1, 2] {
        let mut hv = held();
        id_checks::rebuild_boot_spe(&mut hv, spe_type);
        let before = hv.clone();
        let d = hv.dispatch(&request(boot_spe().id, 0));
        let HypercallDisposition::Answered(answer) = &d else {
            panic!("type {spe_type}: {d:?}");
        };
        assert_eq!(answer.r3, 0x0000_0001_FFFF_FFFA, "type {spe_type}");
        assert_eq!(answer.outputs(), Some([0; 7]), "type {spe_type}");
        assert_eq!(d, no_entry(), "type {spe_type}");
        assert_eq!(hv, before, "type {spe_type}");
    }
}

#[test]
fn r4_to_r10_do_not_change_the_answer_for_a_type_1_spe() {
    // lv1 keeps r4 at entry [OFW-4.93 lv1 a:0x2FD3C0] and uses it only
    // after the +192 step [OFW-4.93 lv1 a:0x2FD63C-0x2FD65C]; it reads no
    // other input.
    let mut hv = held();
    for spu in [0, 1, 6, u64::MAX] {
        let mut r = request(boot_spe().id, spu);
        r.inputs[2..].copy_from_slice(&[u64::MAX, 1, 2, 3, 4, 1 << 63]);
        assert_eq!(hv.dispatch(&r), no_entry(), "SPU {spu:#x}");
    }
}

#[test]
fn an_id_of_a_port_an_outlet_an_address_space_or_a_released_id_gets_no_entry() {
    // Each id fails the handler's object or class step
    // [OFW-4.93 lv1 a:0x2FD538-0x2FD544] and gets `LV1_NO_ENTRY` marked for
    // r3 [OFW-4.93 lv1 a:0x2FD548-0x2FD554]; so does the id of an SPE that
    // hypercall 54 destroyed, and the id of a destroyed port.
    id_checks::assert_non_spe_ids_get_no_entry(held, |id| request(id, 0), true);
}

#[test]
fn an_id_that_names_no_held_object_is_refused() {
    id_checks::assert_unheld_id_refused(
        held,
        |id| request(id, 0),
        "an SPE enable call whose spe id names no object CellGov holds",
    );
}

#[test]
fn an_spe_of_a_type_with_no_read_state_is_refused() {
    id_checks::assert_spe_type_refused(
        held,
        |id| request(id, 0),
        3,
        "an SPE enable call on an SPE whose type's +192 doubleword no read gives",
    );
}

#[test]
fn a_firmware_whose_handler_is_not_read_is_refused() {
    let what = "an SPE enable call at a firmware whose lv1 handler is not read";
    let hv = held();
    let state = PlugState {
        spaces: hv.address_spaces(),
        spes: hv.groups().spe().spes(),
        bitmaps: hv.irq_state_bitmaps(),
        ports: hv.event_receive_ports(),
        storage: &GuestMemory::new(0),
    };
    let r = request(boot_spe().id, 0);
    for firmware in [None, Some("4.92"), Some("3.55")] {
        assert_eq!(
            enable(
                &r,
                firmware,
                &state,
                hv.groups().interrupt().paused(),
                hv.groups().spe()
            ),
            refused(&r, what),
            "{firmware:?}"
        );
    }
}

#[test]
fn the_hypervisor_dispatches_207_to_the_spe_group() {
    assert!(answered_numbers().contains(&ENABLE_LOGICAL_SPE));
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let r = request(boot_spe().id, 0);
    assert_eq!(
        hv.dispatch(&r),
        refused(
            &r,
            "an SPE enable call whose spe id names no object CellGov holds"
        )
    );
}
