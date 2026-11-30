use super::*;
use crate::group::spe::LogicalSpe;
use crate::{answered_numbers, Hypervisor};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::event_port::game_os_port_id;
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
fn request(spe_id: u64, resource: u64) -> HypercallRequest {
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

fn spe(id: u64, spe_type: u64) -> LogicalSpe {
    LogicalSpe {
        id,
        spe_type,
        vas_id: 2,
        area: 0x0000_4c00_0028_0000,
        shadow: 0x0000_3000_0000_6000,
        shadow_real: 0x1100_0000,
    }
}

/// A state that holds the type 1 SPE `id`.
fn spes(id: u64) -> LogicalSpeState {
    let mut spes = LogicalSpeState::default();
    spes.construct(spe(id, 1));
    spes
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
    let d = enable(
        &request(boot_spe().id, 0),
        Some("4.93"),
        &spes(boot_spe().id),
    );
    let HypercallDisposition::Answered(answer) = &d else {
        panic!("{d:?}");
    };
    assert_eq!(answer.r3, 0x0000_0001_FFFF_FFFA);
    assert_eq!(answer.outputs(), Some([0; 7]));
    assert_eq!(d, no_entry());
}

/// lv1 keeps r4 at entry [OFW-4.93 lv1 a:0x2FD3C0] and uses it only
/// after the +192 step [OFW-4.93 lv1 a:0x2FD63C-0x2FD65C]; it reads no
/// other input.
#[test]
fn r4_to_r10_do_not_change_the_answer() {
    for resource in [0, 1, 6, u64::MAX] {
        let mut r = request(boot_spe().id, resource);
        r.inputs[2..].copy_from_slice(&[u64::MAX, 1, 2, 3, 4, 1 << 63]);
        assert_eq!(
            enable(&r, Some("4.93"), &spes(boot_spe().id)),
            no_entry(),
            "resource {resource:#x}"
        );
    }
}

/// The boot SPE's outlet and port ids and the id 2 name objects of other
/// kinds, and the next id names an object that no read gives.
#[test]
fn an_spe_id_that_names_no_constructed_spe_is_refused() {
    let what = "an SPE enable call on an spe id that the hypervisor did not construct";
    let port = game_os_port_id("4.93", 0, 0x8000_0000_0004_f218).expect("the boot SPE's port id");
    for id in [
        boot_spe().id + 1,
        boot_spe().outlets[0],
        port,
        2,
        0,
        u64::MAX,
    ] {
        let r = request(id, 0);
        assert_eq!(
            enable(&r, Some("4.93"), &spes(boot_spe().id)),
            refused(&r, what),
            "spe id {id}"
        );
    }
}

#[test]
fn an_spe_that_is_not_type_1_is_refused() {
    let what = "an SPE enable call on an SPE whose type's +192 doubleword no read gives";
    for spe_type in [0, 2] {
        let mut held = LogicalSpeState::default();
        held.construct(spe(boot_spe().id, spe_type));
        let r = request(boot_spe().id, 0);
        assert_eq!(
            enable(&r, Some("4.93"), &held),
            refused(&r, what),
            "type {spe_type}"
        );
    }
}

#[test]
fn a_firmware_whose_handler_is_not_read_is_refused() {
    let what = "an SPE enable call at a firmware whose lv1 handler is not read";
    let r = request(boot_spe().id, 0);
    for firmware in [None, Some("4.92"), Some("3.55")] {
        assert_eq!(
            enable(&r, firmware, &spes(boot_spe().id)),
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
            "an SPE enable call on an spe id that the hypervisor did not construct"
        )
    );
}
