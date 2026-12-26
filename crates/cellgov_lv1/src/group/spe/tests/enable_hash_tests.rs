use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

fn state(list: &[(u64, u64)]) -> EnabledSpeState {
    let mut state = EnabledSpeState::default();
    for &(spe, spu) in list {
        state.set(EnabledSpe { spe, spu });
    }
    state
}

#[test]
fn enabled_spe_sync_term_lane_vector_golden_in_spe_id_order() {
    let lane = |object, field, value| contribution(LaneIndex::new(197, object, field, 0), value);
    let sum = [
        lane(0, 0, 1),
        lane(0, 1, 32),
        lane(0, 2, 5),
        lane(1, 0, 1),
        lane(1, 1, 36),
        lane(1, 2, 3),
    ]
    .into_iter()
    .fold(0u128, u128::wrapping_add);
    assert_eq!(state(&[(36, 3), (32, 5)]).sync_term(), sum);
}

#[test]
fn each_enabled_spe_and_each_field_moves_the_term() {
    let one = state(&[(32, 0)]).sync_term();
    assert_ne!(one, 0);
    for other in [&[][..], &[(32, 1)], &[(36, 0)], &[(32, 0), (36, 1)]] {
        assert_ne!(state(other).sync_term(), one, "{other:?}");
    }
}

#[test]
fn the_group_state_term_adds_the_enabled_spes() {
    let mut group = SpeState::default();
    group.apply(SpeChange::Enabled(EnabledSpe { spe: 32, spu: 0 }));
    assert_eq!(group.sync_term(), state(&[(32, 0)]).sync_term());
}
