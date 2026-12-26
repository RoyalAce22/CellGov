use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

/// - [OFW-4.93 lv1 a:0x21F5F0-0x21F618] takes the indices 5 and 4 for an open.
/// - [OFW-4.93 lv1 a:0x213624-0x213638] takes 7 plus the slot for a context.
#[test]
fn an_outlet_sync_term_lane_vector_golden() {
    let term = |index, id| {
        let lane = |field, value| contribution(LaneIndex::new(227, index, field, 0), value);
        lane(0, 1).wrapping_add(lane(1, id))
    };
    let mut state = GpuState::default();
    state.apply(GpuChange::OutletsOpened([26, 27]));
    let open = term(5, 26).wrapping_add(term(4, 27));
    assert_eq!(state.sync_term(), open);
    let (slot, outlet) = (2, 57);
    state.apply(GpuChange::ContextOutletConstructed { slot, outlet });
    assert_eq!(state.sync_term(), open.wrapping_add(term(9, 57)));
}
