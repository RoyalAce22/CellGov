//! A transfer split into its parts in separate ranges of main storage.

use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::MfcTagId;

use crate::{DmaDirection, DmaRequest, MfcOrdering};

fn range(start: u64, length: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(start), length).expect("range fits")
}

/// A transfer of 0x300 bytes between local store 0x1000 and main storage.
fn transfer(direction: DmaDirection) -> DmaRequest {
    let (local, main) = (range(0x1000, 0x300), range(0x9F00, 0x300));
    let (source, destination) = match direction {
        DmaDirection::Get => (main, local),
        DmaDirection::Put => (local, main),
    };
    DmaRequest::new(direction, source, destination, UnitId::new(2))
        .expect("equal lengths")
        .with_tag_id(MfcTagId::new(5).expect("tag 5"))
        .with_ordering(MfcOrdering::Fence)
        .with_command_word(0x22)
        .with_stall_notify()
}

#[test]
fn each_part_moves_the_next_bytes_of_the_local_store_to_or_from_its_own_range() {
    let main = [range(0x9F00, 0x100), range(0x4000, 0x180), range(0, 0x80)];
    let local = [(0x1000, 0x100), (0x1100, 0x180), (0x1280, 0x80)];
    // Only the first part keeps the ordering. Only the last part keeps the
    // slot and the stall.
    let kept = [
        (MfcOrdering::Fence, false),
        (MfcOrdering::None, false),
        (MfcOrdering::None, true),
    ];
    for direction in [DmaDirection::Get, DmaDirection::Put] {
        let whole = transfer(direction);
        let parts = whole.placed_in(&main).expect("the ranges add up");
        assert_eq!(parts.len(), 3);
        assert_eq!(DmaRequest::whole_of(&parts), Some(whole));
        for (n, part) in parts.into_iter().enumerate() {
            let local = range(local[n].0, local[n].1);
            let ends = match direction {
                DmaDirection::Get => (main[n], local),
                DmaDirection::Put => (local, main[n]),
            };
            assert_eq!((part.source(), part.destination()), ends, "part {n}");
            let (ordering, last) = kept[n];
            assert_eq!(part.ordering(), ordering, "part {n}");
            assert_eq!((part.holds_slot(), part.stall_notify()), (last, last));
            assert_eq!(part.part_follows(), !last, "part {n}");
            assert_eq!(
                (part.issuer(), part.tag_id(), part.command_word()),
                (whole.issuer(), whole.tag_id(), whole.command_word())
            );
        }
    }
}

#[test]
fn ranges_that_do_not_add_up_to_the_transfer_give_no_parts() {
    let whole = transfer(DmaDirection::Put);
    let rows: [&[ByteRange]; 4] = [
        &[],
        &[range(0, 0x2FF)],
        &[range(0, 0x301)],
        &[range(0, 0x300), range(0x4000, 1)],
    ];
    for main in rows {
        assert_eq!(whole.placed_in(main), None, "{main:?}");
    }
    // No part reaches past the end of the transfer.
    assert_eq!(whole.part(0x200, 0x101), None);
}
