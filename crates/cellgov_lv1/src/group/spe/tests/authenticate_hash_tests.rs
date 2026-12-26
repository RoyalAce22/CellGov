use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

const BLOCK: u64 = 0x8000_0000_00A0_1190;

fn state(list: &[(u64, u64)]) -> SpeRequestState {
    let mut state = SpeRequestState::default();
    for &(spe, block) in list {
        state.start(SpeRequest { spe, block });
    }
    state
}

#[test]
fn spe_request_sync_term_lane_vector_golden_in_spe_id_order() {
    let lane = |object, field, value| contribution(LaneIndex::new(199, object, field, 0), value);
    let sum = [
        lane(0, 0, 1),
        lane(0, 1, 11),
        lane(0, 2, BLOCK),
        lane(1, 0, 1),
        lane(1, 1, 12),
        lane(1, 2, 5),
    ]
    .into_iter()
    .fold(0u128, u128::wrapping_add);
    assert_eq!(state(&[(12, 5), (11, BLOCK)]).sync_term(), sum);
}

#[test]
fn the_group_state_term_adds_the_requests() {
    let mut group = SpeState::default();
    group.apply(SpeChange::RequestStarted(SpeRequest {
        spe: 11,
        block: BLOCK,
    }));
    let term = state(&[(11, BLOCK)]).sync_term();
    assert_ne!(term, 0);
    assert_eq!(group.sync_term(), term);
}
