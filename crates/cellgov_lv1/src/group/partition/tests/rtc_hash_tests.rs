use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

#[test]
fn clock_read_sync_term_is_the_golden_lane_vector_of_the_last_read() {
    let lane = |field, value| contribution(LaneIndex::new(161, 0, field, 0), value);
    let mut state = PartitionState::default();
    assert_eq!(state.sync_term(), 0);
    for (word, time_base) in [(0, 7_980_000), (0x1234, 0x5678_9ABC_DEF0)] {
        state.apply(PartitionChange::ClockRead(ClockRead { word, time_base }));
        let sum = lane(0, 1)
            .wrapping_add(lane(1, u64::from(word)))
            .wrapping_add(lane(2, time_base));
        assert_eq!(state.sync_term(), sum, "word {word:#x}");
    }
}
