//! The front of a transfer: its first bytes, without the command's slot
//! or its stall-and-notify flag.

use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::MfcTagId;

use crate::{DmaDirection, DmaRequest, MfcOrdering};

const SOURCE: u64 = 0x1000;
const DESTINATION: u64 = 0x9000;
const LEN: u64 = 0x100;

fn range(start: u64, length: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(start), length).expect("range fits")
}

/// A transfer of [`LEN`] bytes that holds a slot and stalls its list,
/// with every other attribute set.
fn transfer() -> DmaRequest {
    DmaRequest::new(
        DmaDirection::Put,
        range(SOURCE, LEN),
        range(DESTINATION, LEN),
        UnitId::new(3),
    )
    .expect("equal lengths")
    .with_tag_id(MfcTagId::new(5).expect("in range"))
    .with_ordering(MfcOrdering::Fence)
    .with_command_word(0x22)
    .with_local_store_source()
    .with_stall_notify()
}

#[test]
fn a_front_keeps_the_leading_bytes_and_the_attributes_but_not_the_slot_or_the_stall() {
    // (the front's length, whether the transfer has a front of it).
    // Sorted by length.
    let rows = [
        (0, false),
        (1, true),
        (LEN / 2, true),
        (LEN - 1, true),
        (LEN, false),
        (LEN + 1, false),
    ];
    for (len, has_front) in rows {
        let want = has_front.then(|| {
            DmaRequest::new(
                DmaDirection::Put,
                range(SOURCE, len),
                range(DESTINATION, len),
                UnitId::new(3),
            )
            .expect("equal lengths")
            .with_tag_id(MfcTagId::new(5).expect("in range"))
            .with_ordering(MfcOrdering::Fence)
            .with_command_word(0x22)
            .with_local_store_source()
            .without_slot()
        });
        assert_eq!(transfer().front(len), want, "front of {len:#x} bytes");
    }
}
