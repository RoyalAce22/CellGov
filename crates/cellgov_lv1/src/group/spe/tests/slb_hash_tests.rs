use super::*;
use crate::group::spe::SpeState;
use cellgov_mem::lanes::{contribution, LaneIndex};

fn state(list: &[(u64, u64, u64, u64)]) -> SpeSlbState {
    let mut state = SpeSlbState::default();
    for &(spe, index, esid, vsid) in list {
        state.set(SpeSlbEntry {
            spe,
            index,
            esid,
            vsid,
        });
    }
    state
}

#[test]
fn slb_sync_term_lane_vector_golden_in_spe_id_and_index_order() {
    let lane = |object, field, value| contribution(LaneIndex::new(198, object, field, 0), value);
    let sum = [
        lane(0, 0, 1),
        lane(0, 1, 11),
        lane(0, 2, 2),
        lane(0, 3, 9),
        lane(0, 4, 10),
        lane(1, 0, 1),
        lane(1, 1, 11),
        lane(1, 2, 7),
        lane(1, 3, 0x3800_0000),
        lane(1, 4, 0x400),
        lane(2, 0, 1),
        lane(2, 1, 12),
        lane(2, 2, 0),
        lane(2, 3, 5),
        lane(2, 4, 6),
    ]
    .into_iter()
    .fold(0u128, u128::wrapping_add);
    let entries = [(12, 0, 5, 6), (11, 7, 0x3800_0000, 0x400), (11, 2, 9, 10)];
    assert_eq!(state(&entries).sync_term(), sum);
}

#[test]
fn the_group_state_term_adds_the_slb_entries_and_a_cleared_entry_removes_its_term() {
    let entry = |esid, vsid| SpeSlbEntry {
        spe: 11,
        index: 2,
        esid,
        vsid,
    };
    let mut group = SpeState::default();
    group.apply(SpeChange::SlbEntrySet(entry(5, 6)));
    assert_eq!(group.sync_term(), state(&[(11, 2, 5, 6)]).sync_term());
    group.apply(SpeChange::SlbEntrySet(entry(0, 0)));
    assert_eq!(group, SpeState::default());
}
