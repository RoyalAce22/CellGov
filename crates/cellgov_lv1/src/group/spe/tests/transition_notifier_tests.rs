use super::*;
use crate::group::interrupt::event_port::{EventReceivePort, EventReceivePortState};
use crate::group::memory::address_space::AddressSpaceState;
use crate::group::spe::{EnabledSpe, LogicalSpe, LogicalSpeState};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::event_port::game_os_port_id;
use cellgov_ps3_abi::lv1::spe::{
    game_os_spe_call, GameOsSpeCall, LOGICAL_SPE_TYPE_0, LOGICAL_SPE_TYPE_1, LOGICAL_SPE_TYPE_2,
};
use cellgov_time::GuestTicks;

/// The 4.93 kernel's boot SPE construct
/// [OFW-4.93 lv2_kernel a:0x800000000004f188], with the ids that the
/// capture `lv2_logical_spe_object` reads.
fn boot_spe() -> &'static GameOsSpeCall {
    game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot SPE's ids")
}

fn boot_spe_id() -> u64 {
    boot_spe().id
}

/// The port id of the kernel's boot SPE port call
/// [OFW-4.93 lv2_kernel a:0x800000000004f218], which the same capture
/// reads at +88 of the SPE object.
fn boot_port_id() -> u64 {
    game_os_port_id("4.93", 0, 0x8000_0000_0004_f218).expect("the boot SPE's port id")
}

/// The mask of the kernel's boot call
/// [OFW-4.93 lv2_kernel a:0x800000000004f22c].
const BOOT_MASK: u64 = 1;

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

fn ports(id: u64) -> EventReceivePortState {
    let mut ports = EventReceivePortState::default();
    ports.construct(EventReceivePort::new(id));
    ports
}

/// The call on a table of `spes` and `ports`, with no address space.
fn call(
    r: &HypercallRequest,
    firmware: Option<&str>,
    spes: &LogicalSpeState,
    ports: &EventReceivePortState,
) -> HypercallDisposition {
    let spaces = AddressSpaceState::default();
    let table = ObjectTable {
        ports,
        spes,
        spaces: &spaces,
    };
    set_notifier(r, firmware, &table, &EnabledSpeState::default())
}

fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: SET_SPE_TRANSITION_NOTIFIER,
        unit: r.unit,
        pc: r.pc,
        what: unmodelled(what),
    })
}

fn answered(r3: u64, changes: &[SpeChange]) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(r3, []);
    for change in changes {
        answer.push_change(change.clone());
    }
    HypercallDisposition::Answered(answer)
}

#[test]
fn the_boot_call_keeps_the_notifier_with_r3_to_r10_cleared() {
    let d = call(
        &request(boot_spe_id(), BOOT_MASK, boot_port_id()),
        Some("4.93"),
        &spes(boot_spe_id()),
        &ports(boot_port_id()),
    );
    let HypercallDisposition::Answered(answer) = &d else {
        panic!("{d:?}");
    };
    assert_eq!(answer.r3, 0);
    assert_eq!(answer.outputs(), Some([0; 7]));
    assert_eq!(
        d,
        answered(
            0,
            &[SpeChange::NotifierSet(TransitionNotifier {
                spe: boot_spe_id(),
                port: boot_port_id(),
                mask: BOOT_MASK,
            })]
        )
    );
}

#[test]
fn port_0_removes_the_notifier_whatever_the_mask() {
    // The worker's r5 = 0 path passes the mask 0 to the method
    // [OFW-4.93 lv1 a:0x2FCF38-0x2FCF64].
    for mask in [0, BOOT_MASK, 0b1000, u64::MAX] {
        assert_eq!(
            call(
                &request(boot_spe_id(), mask, 0),
                Some("4.93"),
                &spes(boot_spe_id()),
                &EventReceivePortState::default(),
            ),
            answered(0, &[SpeChange::NotifierCleared(boot_spe_id())]),
            "mask {mask:#x}"
        );
    }
}

#[test]
fn port_0_on_a_type_0_or_type_2_spe_removes_the_notifier() {
    // The +184 doubleword of a new type 0 or type 2 SPE passes lv1's call
    // function [OFW-4.93 lv1 a:0x2FB7B8-0x2FB7D8]
    // [OFW-4.93 lv1 a:0x318750-0x318770] [OFW-4.93 lv1 a:0x2F9A98-0x2F9AE8].
    for spe_type in [LOGICAL_SPE_TYPE_0, LOGICAL_SPE_TYPE_2] {
        let mut held = LogicalSpeState::default();
        held.construct(spe(boot_spe_id(), spe_type));
        assert_eq!(
            call(
                &request(boot_spe_id(), 0, 0),
                Some("4.93"),
                &held,
                &EventReceivePortState::default(),
            ),
            answered(0, &[SpeChange::NotifierCleared(boot_spe_id())]),
            "type {spe_type}"
        );
    }
}

#[test]
fn an_spe_of_a_type_with_no_read_flags_is_refused_after_the_port_checks() {
    // lv1 has no worker for a type above 2, so no read gives the +184
    // doubleword of such an SPE. lv1 checks r5 before its call function
    // tests +184 [OFW-4.93 lv1 a:0x2FCC60-0x2FCEC4], so an r5 that names the
    // SPE itself still gets -6 marked for r5.
    let what =
        "an SPE transition notifier call on an SPE whose type's +184 doubleword no read gives clear of the call function's busy bits";
    let mut held = LogicalSpeState::default();
    held.construct(spe(boot_spe_id(), 3));
    for port in [0, boot_port_id()] {
        let r = request(boot_spe_id(), BOOT_MASK, port);
        assert_eq!(
            call(&r, Some("4.93"), &held, &ports(boot_port_id())),
            refused(&r, what),
            "port {port}"
        );
    }
    assert_eq!(
        call(
            &request(boot_spe_id(), BOOT_MASK, boot_spe_id()),
            Some("4.93"),
            &held,
            &ports(boot_port_id())
        ),
        answered(0x0000_0004_FFFF_FFFA, &[])
    );
}

#[test]
fn the_busy_check_reads_the_flags_of_an_enabled_spe_and_not_its_types_flags() {
    // No guest call enables a type 3 SPE. Its type gives no +184 doubleword,
    // so only the enabled value can pass the check
    // [OFW-4.93 lv1 a:0x2FBC98-0x2FBCAC].
    let id = boot_spe_id();
    let mut hv = crate::Hypervisor::new();
    hv.set_firmware("4.93");
    hv.apply_change_unchecked(SpeChange::Constructed(spe(id, 3)).into());
    let r = request(id, 0, 0);
    let what =
        "an SPE transition notifier call on an SPE whose type's +184 doubleword no read gives clear of the call function's busy bits";
    assert_eq!(hv.dispatch(&r), refused(&r, what));
    hv.apply_change_unchecked(SpeChange::Enabled(EnabledSpe { spe: id, spu: 0 }).into());
    assert_eq!(
        hv.dispatch(&r),
        answered(0, &[SpeChange::NotifierCleared(id)])
    );
}

#[test]
fn a_mask_bit_outside_the_types_mask_answers_minus_17_with_r4_marked_and_keeps_no_notifier() {
    for (spe_type, accepted) in ACCEPTED_MASKS {
        for mask in [
            accepted + 1,
            accepted + 2,
            1 << 32,
            1 << 63,
            !accepted,
            u64::MAX,
        ] {
            let mut held = LogicalSpeState::default();
            held.construct(spe(boot_spe_id(), spe_type));
            assert_eq!(
                call(
                    &request(boot_spe_id(), mask, boot_port_id()),
                    Some("4.93"),
                    &held,
                    &ports(boot_port_id()),
                ),
                answered(0x0000_0002_FFFF_FFEF, &[]),
                "type {spe_type}, mask {mask:#x}"
            );
        }
    }
}

/// Each SPE type with the doubleword that its worker stores at +160 of the
/// SPE: type 0 [OFW-4.93 lv1 a:0x2FB844-0x2FB84C], type 1
/// [OFW-4.93 lv1 a:0x3159C4-0x3159CC] and type 2
/// [OFW-4.93 lv1 a:0x3187DC-0x3187E4].
const ACCEPTED_MASKS: [(u64, u64); 3] = [
    (LOGICAL_SPE_TYPE_0, 7),
    (LOGICAL_SPE_TYPE_1, 7),
    (LOGICAL_SPE_TYPE_2, 31),
];

#[test]
fn each_mask_inside_the_types_mask_is_kept() {
    for (spe_type, accepted) in ACCEPTED_MASKS {
        for mask in 0..=accepted {
            let mut held = LogicalSpeState::default();
            held.construct(spe(boot_spe_id(), spe_type));
            assert_eq!(
                call(
                    &request(boot_spe_id(), mask, boot_port_id()),
                    Some("4.93"),
                    &held,
                    &ports(boot_port_id()),
                ),
                answered(
                    0,
                    &[SpeChange::NotifierSet(TransitionNotifier {
                        spe: boot_spe_id(),
                        port: boot_port_id(),
                        mask,
                    })]
                ),
                "type {spe_type}, mask {mask:#x}"
            );
        }
    }
}

#[test]
fn an_spe_id_that_names_no_held_object_is_refused() {
    let what = "an SPE transition notifier call whose spe id names no object CellGov holds";
    for id in [boot_spe_id() + 1, 0] {
        let r = request(id, BOOT_MASK, boot_port_id());
        assert_eq!(
            call(
                &r,
                Some("4.93"),
                &spes(boot_spe_id()),
                &ports(boot_port_id())
            ),
            refused(&r, what),
            "spe id {id}"
        );
    }
}

#[test]
fn the_spe_lookup_comes_before_the_port_and_the_mask() {
    // lv1 looks up the SPE before it reads r5
    // [OFW-4.93 lv1 a:0x2FCAC0-0x2FCC5C].
    let what = "an SPE transition notifier call whose spe id names no object CellGov holds";
    for (mask, port) in [(BOOT_MASK, 0), (BOOT_MASK, 17), (u64::MAX, boot_port_id())] {
        let r = request(boot_spe_id() + 1, mask, port);
        assert_eq!(
            call(
                &r,
                Some("4.93"),
                &spes(boot_spe_id()),
                &ports(boot_port_id())
            ),
            refused(&r, what),
            "mask {mask:#x}, port {port}"
        );
    }
}

#[test]
fn a_port_id_that_names_no_held_object_is_refused() {
    // The first id names the class 0 irq outlet of the boot SPE, which this
    // table does not hold, and 12 names an object that no read gives.
    let what = "an SPE transition notifier call whose port id names no object CellGov holds";
    let outlet_0 = boot_spe().outlets[0];
    for port in [outlet_0, 12, boot_port_id() + 1, u64::MAX] {
        let r = request(boot_spe_id(), BOOT_MASK, port);
        assert_eq!(
            call(
                &r,
                Some("4.93"),
                &spes(boot_spe_id()),
                &ports(boot_port_id())
            ),
            refused(&r, what),
            "port {port}"
        );
    }
}

#[test]
fn the_port_lookup_comes_before_the_mask_check() {
    // lv1 looks up the port before its method checks the mask
    // [OFW-4.93 lv1 a:0x2FCC60-0x2FCEC0] [OFW-4.93 lv1 a:0x2FA4FC-0x2FA52C].
    let r = request(boot_spe_id(), u64::MAX, boot_port_id() + 1);
    assert_eq!(
        call(
            &r,
            Some("4.93"),
            &spes(boot_spe_id()),
            &ports(boot_port_id())
        ),
        refused(
            &r,
            "an SPE transition notifier call whose port id names no object CellGov holds"
        )
    );
}

#[test]
fn a_port_on_an_spe_whose_accepted_mask_has_no_read_is_refused() {
    // No guest call enables a type 3 SPE. The enabled +184 doubleword takes
    // the call past the busy check.
    let what = "an SPE transition notifier call on an SPE whose type's accepted mask no read gives";
    let id = boot_spe_id();
    let mut hv = crate::Hypervisor::new();
    hv.set_firmware("4.93");
    hv.hold_boot_objects_below(boot_port_id() + 1);
    hv.apply_change_unchecked(SpeChange::Constructed(spe(id, 3)).into());
    hv.apply_change_unchecked(SpeChange::Enabled(EnabledSpe { spe: id, spu: 0 }).into());
    let r = request(id, BOOT_MASK, boot_port_id());
    assert_eq!(hv.dispatch(&r), refused(&r, what));
}

#[test]
fn a_firmware_whose_handler_is_not_read_is_refused() {
    let what = "an SPE transition notifier call at a firmware whose lv1 handler is not read";
    let r = request(boot_spe_id(), BOOT_MASK, boot_port_id());
    for firmware in [None, Some("4.92"), Some("3.55")] {
        assert_eq!(
            call(&r, firmware, &spes(boot_spe_id()), &ports(boot_port_id())),
            refused(&r, what),
            "{firmware:?}"
        );
    }
}
