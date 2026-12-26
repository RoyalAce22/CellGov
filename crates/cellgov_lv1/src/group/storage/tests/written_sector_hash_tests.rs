use super::super::registration::{StorageChange, StorageState};
use super::*;
use cellgov_mem::lanes::{bytes_term, contribution, LaneIndex};

fn place(device: u64, region: u64, sector: u64) -> SectorPlace {
    SectorPlace {
        device,
        region,
        sector,
    }
}

/// The sync-state term of a state after these writes, in order.
fn term_after(writes: &[(SectorPlace, [u8; 512])]) -> u128 {
    let mut state = StorageState::default();
    for (place, bytes) in writes {
        state.apply(StorageChange::SectorWritten(*place, Arc::from(&bytes[..])));
    }
    state.sync_term()
}

#[test]
fn written_sector_sync_term_lane_vector_golden() {
    let mut bytes = [0; 512];
    bytes[511] = 0x5A;
    let object = 0x4200_0000_0000_00C9;
    let presence = contribution(LaneIndex::new(215, object, 0, 0), 1);
    let content = bytes_term(215, &[object, 1, 0], &bytes);
    assert_eq!(
        term_after(&[(place(4, 2, 0xC9), bytes)]),
        presence.wrapping_add(content)
    );
}

#[test]
fn the_term_holds_the_place_and_the_last_bytes_of_each_sector_and_no_order() {
    let at = place(4, 2, 9);
    let (old, new) = ([1; 512], [2; 512]);
    let written = term_after(&[(at, new)]);
    assert_eq!(term_after(&[]), 0);
    assert_eq!(term_after(&[(at, old), (at, new)]), written);
    let other = place(4, 2, 10);
    assert_eq!(
        term_after(&[(at, new), (other, old)]),
        term_after(&[(other, old), (at, new)])
    );
    // A sector of zeroes is a written sector too.
    let others = [
        (at, old),
        (at, [0; 512]),
        (place(3, 2, 9), new),
        (place(4, 3, 9), new),
        (other, new),
    ];
    for (place, bytes) in others {
        let term = term_after(&[(place, bytes)]);
        assert_ne!(term, written, "{place:?}");
        assert_ne!(term, 0, "{place:?}");
    }
}
