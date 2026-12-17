use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

/// Thread 1 set DABR 0x1003 and DABRX 1. The sum holds every nonzero lane
/// of that state.
#[test]
fn dabr_sync_term_lane_vector_golden() {
    let lane = |field, value| contribution(LaneIndex::new(160, 1, field, 0), value);
    let sum = lane(0, 1)
        .wrapping_add(lane(1, 0x1003))
        .wrapping_add(lane(2, 1));
    let mut state = PartitionState::default();
    assert_eq!(state.sync_term(), 0);
    state.apply(PartitionChange::DabrSet(DabrSetting {
        thread: 1,
        dabr: 0x1003,
        dabrx: 1,
    }));
    assert_eq!(state.sync_term(), sum);
}

#[test]
fn dabr_sync_term_sums_each_thread_and_keeps_only_the_last_values_of_a_thread() {
    let lane = |thread, field, value| contribution(LaneIndex::new(160, thread, field, 0), value);
    let term = |thread, dabr, dabrx| {
        lane(thread, 0, 1)
            .wrapping_add(lane(thread, 1, dabr))
            .wrapping_add(lane(thread, 2, dabrx))
    };
    let mut state = PartitionState::default();
    for (thread, dabr, dabrx) in [(0, 0x2000, 2), (1, 0x1003, 1), (0, 0x4000, 3)] {
        state.apply(PartitionChange::DabrSet(DabrSetting {
            thread,
            dabr,
            dabrx,
        }));
    }
    assert_eq!(
        state.sync_term(),
        term(0, 0x4000, 3).wrapping_add(term(1, 0x1003, 1))
    );
}

#[test]
fn a_set_of_dabr_0_adds_a_term_that_names_its_thread() {
    let set = |thread| {
        let mut state = PartitionState::default();
        state.apply(PartitionChange::DabrSet(DabrSetting {
            thread,
            dabr: 0,
            dabrx: 1,
        }));
        state.sync_term()
    };
    assert_ne!(set(0), 0);
    assert_ne!(set(0), set(1));
}
