//! The text each direct-write site's shared-view guard asserts and logs.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_time::{Budget, GuestTicks};
use cellgov_trace::HostWriter;

use super::*;
use crate::runtime::state::Runtime;

const SHARED: u64 = 0x2000;

fn build_with_shared_view() -> Runtime {
    let mut rt = Runtime::new(GuestMemory::new(16), Budget::new(4), 100);
    let child = AddressSpaceId::new(1);
    rt.create_address_space(child).expect("space 1 is free");
    rt.register_shared_mapping(11, 0x40, &[(AddressSpaceId::BOOT, SHARED), (child, 0x3000)])
        .expect("both views sit clear of every region");
    rt
}

fn range4() -> ByteRange {
    ByteRange::new(GuestAddr::new(SHARED), 4).expect("range")
}

/// The site and the details of the first invariant break of `rt`.
#[cfg(not(debug_assertions))]
fn first_break(rt: &Runtime) -> Option<(&'static str, String)> {
    let first = rt.lv2_host().observability().first_invariant_break()?;
    Some((first.broken.site, first.broken.details))
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(
    expected = "placement at 0x2000+0x4 targets a shared view in space 0; no cross-space \
                replication of a placement"
)]
fn a_placement_guard_names_the_placement_and_its_replication() {
    let mut rt = build_with_shared_view();
    let _ = rt.place_bytes(AddressSpaceId::BOOT, range4(), &[0xAB; 4]);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(
    expected = "LV2 SharedWriteIntent at 0x2000+0x4 targets a shared view in space 0; \
                no cross-space replication of LV2 direct commits"
)]
fn an_lv2_write_guard_names_the_intent_and_its_replication() {
    let mut rt = build_with_shared_view();
    let intent = Effect::shared_write(
        range4(),
        WritePayload::from_slice(&[0xAB; 4]),
        UnitId::new(0),
        GuestTicks::new(0),
    );
    rt.apply_lv2_effects(&[intent], AddressSpaceId::BOOT);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(
    expected = "wake payload at 0x2000+0x4 targets a shared view in space 0; no cross-space \
                replication of direct commits"
)]
fn a_wake_payload_guard_names_the_payload_and_its_replication() {
    let mut rt = build_with_shared_view();
    rt.commit_bytes_at(
        HostWriter::WakeContinuation,
        UnitId::new(0),
        SHARED,
        &[0xAB; 4],
    );
}

#[cfg(not(debug_assertions))]
#[test]
fn a_placement_guard_logs_its_site_and_text_in_release() {
    let mut rt = build_with_shared_view();
    rt.place_bytes(AddressSpaceId::BOOT, range4(), &[0xAB; 4])
        .expect("the shared view's region accepts the placement");
    assert_eq!(
        first_break(&rt),
        Some((
            "runtime.place_bytes_targets_shared_view",
            "placement at 0x2000+0x4 targets a shared view in space 0; no cross-space \
             replication of a placement, sibling views are now incoherent"
                .to_owned()
        ))
    );
}

#[cfg(not(debug_assertions))]
#[test]
fn an_lv2_write_guard_logs_its_site_and_text_in_release() {
    let mut rt = build_with_shared_view();
    let intent = Effect::shared_write(
        range4(),
        WritePayload::from_slice(&[0xAB; 4]),
        UnitId::new(0),
        GuestTicks::new(0),
    );
    rt.apply_lv2_effects(&[intent], AddressSpaceId::BOOT);
    assert_eq!(
        first_break(&rt),
        Some((
            "dispatch.lv2_write_targets_shared_view",
            "LV2 SharedWriteIntent at 0x2000+0x4 targets a shared view in space 0; no \
             cross-space replication of LV2 direct commits, sibling views are now incoherent"
                .to_owned()
        ))
    );
}

#[cfg(not(debug_assertions))]
#[test]
fn a_wake_payload_guard_logs_its_site_and_text_in_release() {
    let mut rt = build_with_shared_view();
    rt.commit_bytes_at(
        HostWriter::WakeContinuation,
        UnitId::new(0),
        SHARED,
        &[0xAB; 4],
    );
    assert_eq!(
        first_break(&rt),
        Some((
            "runtime.commit_bytes_at_targets_shared_view",
            "wake payload at 0x2000+0x4 targets a shared view in space 0; no cross-space \
             replication of direct commits, sibling views are now incoherent"
                .to_owned()
        ))
    );
}
