use super::*;
use crate::group::interrupt::InterruptChange;
use crate::group::spe::{LogicalSpe, SpeChange};
use crate::{answered_numbers, Hypervisor};
use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::address_space::game_os_boot_vas_id;
use cellgov_ps3_abi::lv1::call::DESTRUCT_LOGICAL_SPE;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_call, GameOsSpeCall};
use cellgov_time::GuestTicks;

/// The 4.93 kernel's boot SPE construct
/// [OFW-4.93 lv2_kernel a:0x800000000004f188], with the ids that the
/// capture `lv2_logical_spe_object` reads.
fn boot_spe() -> &'static GameOsSpeCall {
    game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot SPE's ids")
}

/// The kernel's call with `spe_id` in r3 and the resource id `resource`
/// in r4, at the 4.93 kernel's `sc` of hypercall 207
/// [OFW-4.93 lv2_kernel a:0x8000000000035700-0x8000000000035710].
pub(super) fn request(spe_id: u64, resource: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: ENABLE_LOGICAL_SPE,
        inputs: [spe_id, resource, 0, 0, 0, 0, 0, 0],
        pc: 0x8000_0000_0003_5710,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(63_190),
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
        number: ENABLE_LOGICAL_SPE,
        unit: r.unit,
        pc: r.pc,
        what,
    })
}

fn no_entry() -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(0x0000_0001_FFFF_FFFA, []))
}

/// lv1's handler fails the +192 step for a type 1 SPE
/// [OFW-4.93 lv1 a:0x2FD63C-0x2FD64C] [OFW-4.93 lv1 a:0x2FA6B4] and returns
/// `LV1_NO_ENTRY` marked for r3 [OFW-4.93 lv1 a:0x2FD548-0x2FD554].
#[test]
fn a_type_1_spe_answers_no_entry_marked_for_r3_with_r4_to_r10_cleared() {
    let mut hv = held();
    let before = hv.clone();
    let d = hv.dispatch(&request(boot_spe().id, 0));
    let HypercallDisposition::Answered(answer) = &d else {
        panic!("{d:?}");
    };
    assert_eq!(answer.r3, 0x0000_0001_FFFF_FFFA);
    assert_eq!(answer.outputs(), Some([0; 7]));
    assert_eq!(d, no_entry());
    assert_eq!(hv, before);
}

/// lv1 keeps r4 at entry [OFW-4.93 lv1 a:0x2FD3C0] and uses it only
/// after the +192 step [OFW-4.93 lv1 a:0x2FD63C-0x2FD65C]; it reads no
/// other input.
#[test]
fn r4_to_r10_do_not_change_the_answer() {
    let mut hv = held();
    for resource in [0, 1, 6, u64::MAX] {
        let mut r = request(boot_spe().id, resource);
        r.inputs[2..].copy_from_slice(&[u64::MAX, 1, 2, 3, 4, 1 << 63]);
        assert_eq!(hv.dispatch(&r), no_entry(), "resource {resource:#x}");
    }
}

/// Each id fails the handler's object or class step
/// [OFW-4.93 lv1 a:0x2FD538-0x2FD544] and gets `LV1_NO_ENTRY` marked for
/// r3 [OFW-4.93 lv1 a:0x2FD548-0x2FD554]; so does the id of an SPE that
/// hypercall 54 destroyed, and the id of a destroyed port.
#[test]
fn an_id_of_a_port_an_outlet_an_address_space_or_a_released_id_gets_no_entry() {
    let mut hv = held();
    let port = *hv
        .event_receive_ports()
        .ports()
        .keys()
        .next()
        .expect("a boot port below the SPE");
    let vas_id = game_os_boot_vas_id("4.93").expect("the boot vas id");
    for id in [port, boot_spe().outlets[0], vas_id] {
        let before = hv.clone();
        assert_eq!(hv.dispatch(&request(id, 0)), no_entry(), "id {id}");
        assert_eq!(hv, before, "id {id}");
    }
    let mut destroy = request(boot_spe().id, 0);
    destroy.number = DESTRUCT_LOGICAL_SPE;
    assert!(matches!(
        hv.dispatch(&destroy),
        HypercallDisposition::Answered(_)
    ));
    assert_eq!(hv.dispatch(&request(boot_spe().id, 0)), no_entry());
    hv.apply_change_unchecked(InterruptChange::PortDestructed(port).into());
    assert_eq!(hv.dispatch(&request(port, 0)), no_entry());
}

#[test]
fn an_id_that_names_no_held_object_is_refused() {
    let what = "an SPE enable call whose spe id names no object CellGov holds";
    let mut hv = held();
    for id in [boot_spe().id + 100, u64::MAX] {
        let r = request(id, 0);
        assert_eq!(hv.dispatch(&r), refused(&r, what), "id {id}");
    }
}

#[test]
fn an_spe_that_is_not_type_1_is_refused() {
    let what = "an SPE enable call on an SPE whose type's +192 doubleword no read gives";
    for spe_type in [0, 2] {
        let mut hv = held();
        let spe = *hv
            .groups()
            .spe()
            .spes()
            .spe(boot_spe().id)
            .expect("the SPE");
        hv.apply_change_unchecked(SpeChange::Constructed(LogicalSpe { spe_type, ..spe }).into());
        let r = request(boot_spe().id, 0);
        assert_eq!(hv.dispatch(&r), refused(&r, what), "type {spe_type}");
    }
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
            enable(&r, firmware, &state),
            refused(&r, what),
            "{firmware:?}"
        );
    }
}

/// The hypervisor's dispatch reaches the handler through the group's
/// registration: an empty partition gets the handler's spe id refusal.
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
