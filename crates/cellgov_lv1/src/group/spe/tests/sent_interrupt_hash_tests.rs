use super::*;
use crate::group::spe::{LogicalSpe, SpeChange, SpeState};
use cellgov_mem::lanes::{contribution, LaneIndex};

fn class(spe: u64, class: u64) -> SpeInterruptClass {
    SpeInterruptClass { spe, class }
}

fn sent(list: &[SpeInterruptClass]) -> SentInterruptState {
    let mut state = SentInterruptState::default();
    for &class in list {
        state.send(class);
    }
    state
}

#[test]
fn sent_interrupt_sync_term_lane_vector_golden_in_spe_id_and_class_order() {
    let lane = |object, field, value| contribution(LaneIndex::new(201, object, field, 0), value);
    let sum = [
        lane(0, 0, 1),
        lane(0, 1, 11),
        lane(0, 2, 2),
        lane(1, 0, 1),
        lane(1, 1, 12),
        lane(1, 2, 0),
    ]
    .into_iter()
    .fold(0u128, u128::wrapping_add);
    assert_eq!(sent(&[class(12, 0), class(11, 2)]).sync_term(), sum);
}

#[test]
fn the_group_state_adds_a_sent_class_and_drops_it_at_a_rearm_or_a_destruct() {
    let mut group = SpeState::default();
    let spe = LogicalSpe {
        id: 11,
        spe_type: 0,
        vas_id: 2,
        area: 0x0000_4c00_0028_0000,
        shadow: 0x0000_3000_0000_6000,
        shadow_real: 0x1100_0000,
    };
    group.apply(SpeChange::Constructed(spe));
    let no_class = group.clone();
    let all = [class(11, 0), class(11, 2), class(12, 2)];
    for class in all {
        group.apply(SpeChange::InterruptSent(class));
    }
    assert_eq!(group.sent(), &sent(&all));
    let term = no_class.sync_term();
    assert_eq!(group.sync_term(), term.wrapping_add(sent(&all).sync_term()));
    group.apply(SpeChange::InterruptRearmed(class(11, 2)));
    assert_eq!(group.sent(), &sent(&[class(11, 0), class(12, 2)]));
    group.apply(SpeChange::Destructed(11));
    assert_eq!(group.sent(), &sent(&[class(12, 2)]));
}
