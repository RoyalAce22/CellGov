//! The spe id refusals that the SPE handlers of hypercalls 54, 66 and
//! 207 share: a non-SPE id gets no entry, and the
//! handler refuses an unheld id or a non-type-1 SPE.

use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::interrupt::InterruptChange;
use crate::group::spe::{LogicalSpe, SpeChange};
use crate::request::HypercallRequest;
use crate::Hypervisor;
use cellgov_ps3_abi::lv1::address_space::game_os_boot_vas_id;
use cellgov_ps3_abi::lv1::call::DESTRUCT_LOGICAL_SPE;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_call, GameOsSpeCall};

/// The 4.93 kernel's boot SPE construct
/// [OFW-4.93 lv2_kernel a:0x800000000004f188].
fn boot_spe() -> &'static GameOsSpeCall {
    game_os_spe_call("4.93", 0x8000_0000_0004_f188).expect("the boot SPE's ids")
}

/// `LV1_NO_ENTRY` marked for r3, with r4 to r10 cleared.
fn no_entry() -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(0x0000_0001_FFFF_FFFA, []))
}

fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: r.number,
        unit: r.unit,
        pc: r.pc,
        what,
    })
}

/// Asserts that each id below gets no entry and leaves the hypervisor
/// unchanged:
///
/// - a boot event receive port, the boot SPE's class 0 outlet and the
///   boot address space;
/// - the boot SPE after hypercall 54 destroyed it, when
///   `check_destroyed_spe` is true;
/// - the boot port after its destruct.
///
/// `held` builds the hypervisor, and `request` builds the handler's call
/// with the id in r3.
pub(super) fn assert_non_spe_ids_get_no_entry(
    held: fn() -> Hypervisor,
    request: impl Fn(u64) -> HypercallRequest,
    check_destroyed_spe: bool,
) {
    let mut hv = held();
    let port = *hv
        .event_receive_ports()
        .ports()
        .keys()
        .next()
        .expect("a boot port below the SPE");
    let vas_id = game_os_boot_vas_id("4.93").expect("the boot vas id");
    let rows = [
        ("a boot port", port),
        ("the class 0 outlet", boot_spe().outlets[0]),
        ("the boot address space", vas_id),
    ];
    for (row, id) in rows {
        let before = hv.clone();
        assert_eq!(hv.dispatch(&request(id)), no_entry(), "{row}: id {id}");
        assert_eq!(hv, before, "{row}: id {id}");
    }
    if check_destroyed_spe {
        let mut destroy = request(boot_spe().id);
        destroy.number = DESTRUCT_LOGICAL_SPE;
        let d = hv.dispatch(&destroy);
        assert!(
            matches!(d, HypercallDisposition::Answered(_)),
            "the destroy: {d:?}"
        );
        let id = boot_spe().id;
        assert_eq!(
            hv.dispatch(&request(id)),
            no_entry(),
            "the destroyed SPE: id {id}"
        );
    }
    hv.apply_change_unchecked(InterruptChange::PortDestructed(port).into());
    assert_eq!(
        hv.dispatch(&request(port)),
        no_entry(),
        "the destroyed port: id {port}"
    );
}

/// Asserts that the handler refuses an id that names no held object with `what`.
pub(super) fn assert_unheld_id_refused(
    held: fn() -> Hypervisor,
    request: impl Fn(u64) -> HypercallRequest,
    what: &'static str,
) {
    let mut hv = held();
    for id in [boot_spe().id + 100, u64::MAX] {
        let r = request(id);
        assert_eq!(hv.dispatch(&r), refused(&r, what), "id {id}");
    }
}

/// Asserts that the handler refuses the boot SPE, rebuilt as type 0 or type 2,
/// with `what`.
pub(super) fn assert_non_type_1_spe_refused(
    held: fn() -> Hypervisor,
    request: impl Fn(u64) -> HypercallRequest,
    what: &'static str,
) {
    for spe_type in [0, 2] {
        let mut hv = held();
        let spe = *hv
            .groups()
            .spe()
            .spes()
            .spe(boot_spe().id)
            .expect("the SPE");
        hv.apply_change_unchecked(SpeChange::Constructed(LogicalSpe { spe_type, ..spe }).into());
        let r = request(boot_spe().id);
        assert_eq!(
            hv.dispatch(&r),
            refused(&r, what),
            "id {} type {spe_type}",
            boot_spe().id
        );
    }
}
