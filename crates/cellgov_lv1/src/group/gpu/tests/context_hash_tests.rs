use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

#[test]
fn a_context_sync_term_lane_vector_golden() {
    let mut state = GpuState::default();
    state.apply(GpuChange::ContextAllocated {
        slot: 2,
        context: GpuContext {
            memory_slot: 7,
            system_mode: 0x820,
        },
    });
    let sum = [(0, 1), (1, 7), (2, 0x820)]
        .iter()
        .fold(0u128, |sum, &(field, value)| {
            sum.wrapping_add(contribution(LaneIndex::new(219, 2, field, 0), value))
        });
    assert_eq!(state.sync_term(), sum);
}
