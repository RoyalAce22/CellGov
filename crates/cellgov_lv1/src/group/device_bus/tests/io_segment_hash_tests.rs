use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

const SEGMENT_0: IoSegment = IoSegment {
    index: 0,
    size: 0x2_0000,
    page_shift: 12,
};

const SEGMENT_2: IoSegment = IoSegment {
    index: 2,
    size: 0x10_0000,
    page_shift: 16,
};

/// The list holds every nonzero lane of a state with segments 2 and 0,
/// allocated in that order.
#[test]
fn io_segment_sync_term_lane_vector_golden() {
    let lane = |object, field, value| contribution(LaneIndex::new(186, object, field, 0), value);
    let sum = [
        lane(0, 0, 1),
        lane(0, 2, 0x2_0000),
        lane(0, 3, 12),
        lane(1, 0, 1),
        lane(1, 1, 2),
        lane(1, 2, 0x10_0000),
        lane(1, 3, 16),
    ]
    .into_iter()
    .fold(0u128, u128::wrapping_add);
    let mut state = DeviceBusState::default();
    assert_eq!(state.sync_term(), 0);
    state.apply(DeviceBusChange::IoSegmentAllocated(SEGMENT_2));
    state.apply(DeviceBusChange::IoSegmentAllocated(SEGMENT_0));
    assert_eq!(
        state.io_segments().collect::<Vec<_>>(),
        [SEGMENT_0, SEGMENT_2]
    );
    assert_eq!(state.sync_term(), sum);
}
