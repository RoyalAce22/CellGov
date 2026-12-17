use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

const PAGE_0_1: IoPage = IoPage {
    segment: 0,
    page: 1,
};

const ENTRY_0_1: IoPageTableEntry = IoPageTableEntry {
    page: PAGE_0_1,
    lpar_address: 0x30_1000,
    io_id: 1,
    flags: 0xE000_0000_0000_0000,
};

const ENTRY_2_0: IoPageTableEntry = IoPageTableEntry {
    page: IoPage {
        segment: 2,
        page: 0,
    },
    lpar_address: 0x40_0000,
    io_id: 1,
    flags: 0x4000_0000_0000_0800,
};

/// The list holds every nonzero lane of a state with the entries of
/// segment 2 page 0 and segment 0 page 1, written in that order.
#[test]
fn io_page_table_sync_term_lane_vector_golden() {
    let lane = |object, field, value| contribution(LaneIndex::new(187, object, field, 0), value);
    let sum = [
        lane(0, 0, 1),
        lane(0, 2, 1),
        lane(0, 3, 0x30_1000),
        lane(0, 4, 1),
        lane(0, 5, 0xE000_0000_0000_0000),
        lane(1, 0, 1),
        lane(1, 1, 2),
        lane(1, 3, 0x40_0000),
        lane(1, 4, 1),
        lane(1, 5, 0x4000_0000_0000_0800),
    ]
    .into_iter()
    .fold(0u128, u128::wrapping_add);
    let mut state = DeviceBusState::default();
    state.apply(DeviceBusChange::IoPageTableEntryWritten(ENTRY_2_0));
    state.apply(DeviceBusChange::IoPageTableEntryWritten(ENTRY_0_1));
    assert_eq!(
        state.io_page_table().collect::<Vec<_>>(),
        [ENTRY_0_1, ENTRY_2_0]
    );
    assert_eq!(state.sync_term(), sum);
}

/// A clear and a release of the segment each remove the entries that
/// the write added, so the term goes back to the empty state's.
#[test]
fn a_clear_or_a_release_removes_the_entries_from_the_sync_term() {
    let segment = |index| IoSegment {
        index,
        size: 0x2_0000,
        page_shift: 12,
    };
    let mut state = DeviceBusState::default();
    state.apply(DeviceBusChange::IoSegmentAllocated(segment(0)));
    state.apply(DeviceBusChange::IoSegmentAllocated(segment(2)));
    let held = state.sync_term();
    state.apply(DeviceBusChange::IoPageTableEntryWritten(ENTRY_0_1));
    state.apply(DeviceBusChange::IoPageTableEntryWritten(ENTRY_2_0));
    assert_ne!(state.sync_term(), held);
    state.apply(DeviceBusChange::IoPageTableEntryCleared(PAGE_0_1));
    assert_eq!(state.io_page_table().collect::<Vec<_>>(), [ENTRY_2_0]);
    state.apply(DeviceBusChange::IoSegmentReleased(segment(0)));
    assert_eq!(state.io_page_table().collect::<Vec<_>>(), [ENTRY_2_0]);
    state.apply(DeviceBusChange::IoSegmentReleased(segment(2)));
    assert_eq!(state.io_page_table().count(), 0);
    state.apply(DeviceBusChange::IoSegmentAllocated(segment(0)));
    state.apply(DeviceBusChange::IoSegmentAllocated(segment(2)));
    assert_eq!(state.sync_term(), held);
}
