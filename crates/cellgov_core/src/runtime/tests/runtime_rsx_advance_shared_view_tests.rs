//! A label write that the FIFO advance pass lands inside a shared view
//! reaches every sibling view of the segment.

use super::*;
use crate::runtime::spaces::AddressSpaceId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_sync::ReservedLine;

const S1: AddressSpaceId = AddressSpaceId::new(1);

/// The segment's key and size, and the base of each view. View 0 is past
/// the flat region of [`build_with_rsx_and_label_region`].
const KEY: u64 = 7;
const SEG_SIZE: u64 = 0x40;
const VIEW0_BASE: u64 = 0x0002_0000;
const VIEW1_BASE: u64 = 0x3000;

/// Where in the segment the semaphore release lands.
const OFFSET: u64 = 0x10;

const RELEASE: u32 = 0xCAFE_BABE;

fn range(addr: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), 4).expect("a 4-byte range")
}

#[test]
fn an_advance_pass_label_write_in_a_view_reaches_the_sibling_view_and_its_holders() {
    const FIFO_BASE: u32 = 0x200;
    let other = UnitId::new(9);
    // With no label base, the semaphore offset is the label's address.
    let mut rt = build_with_rsx_and_label_region(0);
    rt.set_rsx_mirror_writes(true);
    rt.create_address_space(S1).expect("a fresh space id");
    rt.register_shared_mapping(
        KEY,
        SEG_SIZE,
        &[(AddressSpaceId::BOOT, VIEW0_BASE), (S1, VIEW1_BASE)],
    )
    .expect("two views of one fresh key");
    rt.space_reservations_mut(S1)
        .expect("the child space has a table")
        .insert_or_replace(other, ReservedLine::containing(VIEW1_BASE + OFFSET));
    rt.registry_mut()
        .register_with(|id| RsxOffsetReleaseDriverUnit {
            id,
            steps: Cell::new(0),
            fifo_base: FIFO_BASE,
            put_target: FIFO_BASE + 16,
            sem_offset: (VIEW0_BASE + OFFSET) as u32,
            release_value: RELEASE,
        });

    let mut s1 = rt.step().unwrap();
    rt.commit_step(&mut s1).unwrap();

    assert_eq!(rt.rsx_cursor().get(), FIFO_BASE + 16, "the pass walked");
    let want = Some(RELEASE.to_be_bytes().to_vec());
    assert_eq!(
        rt.memory()
            .read(range(VIEW0_BASE + OFFSET))
            .map(std::borrow::Cow::into_owned),
        want,
        "the label lands in the view it names",
    );
    let child = rt.space_memory(S1).expect("the child space exists");
    assert_eq!(
        child
            .read(range(VIEW1_BASE + OFFSET))
            .map(std::borrow::Cow::into_owned),
        want,
        "the sibling view names the same bytes, at its own base",
    );
    // [PPC-Book2 p:10 s:1.7.3.1] a store by another mechanism into the
    // reservation granule loses the reservation.
    assert!(
        rt.space_reservations(S1)
            .expect("the table survives")
            .get(other)
            .is_none(),
        "a holder over the sibling view loses its reservation",
    );
}
