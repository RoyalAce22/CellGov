//! The spe id checks and SPE set-up that the tests of the logical SPE
//! hypercalls share: a non-SPE id gets no entry, and the handler refuses
//! an unheld id or an SPE of an unread type.

use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::interrupt::InterruptChange;
use crate::group::spe::{shadow_storage, LogicalSpe, SpeChange, SHADOW_STORAGE_BASE};
use crate::request::HypercallRequest;
use crate::{EventReceivePort, Hypervisor};
use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::address_space::game_os_boot_vas_id;
use cellgov_ps3_abi::lv1::call::DESTRUCT_LOGICAL_SPE;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_call, game_os_spe_calls_at, GameOsSpeCall};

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
        what: unmodelled(what),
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

/// Rebuilds the boot SPE of `hv` as an SPE of the type `spe_type`.
pub(super) fn rebuild_boot_spe(hv: &mut Hypervisor, spe_type: u64) {
    let spe = *hv
        .groups()
        .spe()
        .spes()
        .spe(boot_spe().id)
        .expect("the SPE");
    hv.apply_change_unchecked(SpeChange::Constructed(LogicalSpe { spe_type, ..spe }).into());
}

/// Asserts that the handler refuses the boot SPE, rebuilt as the type
/// `spe_type`, with `what`.
pub(super) fn assert_spe_type_refused(
    held: fn() -> Hypervisor,
    request: impl Fn(u64) -> HypercallRequest,
    spe_type: u64,
    what: &'static str,
) {
    let mut hv = held();
    rebuild_boot_spe(&mut hv, spe_type);
    let r = request(boot_spe().id);
    assert_eq!(hv.dispatch(&r), refused(&r, what), "type {spe_type}");
}

/// The 4.93 kernel's type 0 calls, by the index that its loop passes to
/// `enable_logical_spe`; the capture `lv2_logical_spe_type_0_objects`
/// reads each index.
pub(super) fn type_0_calls() -> Vec<&'static GameOsSpeCall> {
    game_os_spe_calls_at("4.93", 0x8000_0000_0003_56dc).collect()
}

/// The real address of the shadow page that [`hold_type_0_spes`] gives
/// the SPE `spe`.
fn shadow_real(spe: u64) -> u64 {
    let calls = type_0_calls();
    let page = calls.iter().position(|call| call.id == spe);
    SHADOW_STORAGE_BASE + 0x1000 * (page.expect("a type 0 SPE") as u64 + 1)
}

/// lv1's write of `status` at +0xF00 of the shadow page of `spe`
/// [OFW-4.93 lv1 a:0x2F97CC-0x2F97D8], in the call `r`.
pub(super) fn status_write(r: &HypercallRequest, spe: u64, status: u64) -> Effect {
    shadow_write(r, spe, 0xF00, status)
}

/// lv1's write of the doubleword `word` at `offset` of the shadow page of
/// `spe`, in the call `r`.
pub(super) fn shadow_write(r: &HypercallRequest, spe: u64, offset: u64, word: u64) -> Effect {
    let address = GuestAddr::new(shadow_real(spe) + offset);
    Effect::SharedWriteIntent {
        range: ByteRange::new(address, 8).expect("the doubleword"),
        bytes: WritePayload::new(word.to_be_bytes().to_vec()),
        source: r.unit,
        source_time: r.tick,
    }
}

/// Storage that holds each shadow page.
pub(super) fn shadow_pages() -> GuestMemory {
    GuestMemory::from_regions(vec![shadow_storage()]).expect("the shadow page storage")
}

/// Gives `hv` each type 0 SPE of the 4.93 kernel's boot, with its shadow
/// page and outlets and no area.
pub(super) fn hold_type_0_spes(hv: &mut Hypervisor) {
    for call in type_0_calls() {
        let spe = LogicalSpe {
            id: call.id,
            spe_type: call.spe_type,
            vas_id: 2,
            area: 0,
            shadow: 0,
            shadow_real: shadow_real(call.id),
        };
        hv.apply_change_unchecked(SpeChange::Constructed(spe).into());
        for outlet in call.outlets {
            let port = EventReceivePort::new(outlet);
            hv.apply_change_unchecked(InterruptChange::OutletConstructed(port).into());
        }
    }
}
