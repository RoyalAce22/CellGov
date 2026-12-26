use super::*;
use crate::group::spe::SpeState;
use cellgov_mem::hash::fnv1a;
use cellgov_mem::lanes::{contribution, LaneIndex};
use cellgov_ps3_abi::lv1::spe::segment_request::SEGMENT_PARAMETER_BYTES;

fn call(spe: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: AUTHENTICATE_PROGRAM_SEGMENT,
        inputs: [spe, 0x8000, 0, 0, 0, 0, 0, 0],
        pc: 0x4EED8,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(50),
        time_base: 0,
    }
}

/// The changes of the SPE 11 up to a mailbox word after its first block,
/// and then the next command.
fn changes() -> Vec<SegmentChange> {
    let request = SegmentRequest::new([7; SEGMENT_PARAMETER_BYTES], vec![8, 9]);
    let found = |command, due| SegmentChange::CommandFound {
        spe: 11,
        command,
        due: GuestTicks::new(due),
    };
    vec![
        SegmentChange::Started(Box::new(SegmentLoad::started(&call(11), 100))),
        SegmentChange::Opened {
            spe: 11,
            request: Box::new(request),
        },
        found(0x100, 900),
        SegmentChange::BlockTaken {
            spe: 11,
            data: HeldBytes(vec![1, 2, 3]),
        },
        SegmentChange::MailboxWritten { spe: 11, word: 6 },
        found(0x140, 1_900),
    ]
}

fn state(changes: impl IntoIterator<Item = SegmentChange>) -> SegmentLoadState {
    let mut state = SegmentLoadState::default();
    for change in changes {
        state.apply(change);
    }
    state
}

/// The term of one load, the object 0 of the source 200, with these lanes
/// and the end of its run time limit: 100 time base counts of 40 ticks
/// after the call at tick 50.
fn golden(values: [u64; 10]) -> u128 {
    let lane = |field, value| contribution(LaneIndex::new(200, 0, field, 0), value);
    let values = values.into_iter().chain([4_050]);
    (1u8..).zip(values).fold(lane(0, 1), |sum, (field, value)| {
        sum.wrapping_add(lane(field, value))
    })
}

#[test]
fn a_run_time_limit_ends_a_request_at_its_signed_time_base_count() {
    // The call is at tick 50, and a time base count is 40 ticks.
    let rows = [
        (0, None),
        (1, Some(90)),
        (i64::MAX as u64, Some(u64::MAX)),
        (1 << 63, Some(50)),
        (u64::MAX, Some(50)),
    ];
    for (limit, end) in rows {
        let load = SegmentLoad::started(&call(11), limit);
        let over = |tick| load.is_over_limit(GuestTicks::new(tick));
        assert_eq!(over(u64::MAX), end.is_some(), "{limit:#x}");
        if let Some(end) = end {
            assert_eq!((over(end - 1), over(end)), (false, true), "{limit:#x}");
        }
    }
}

#[test]
fn segment_load_sync_term_lane_vector_golden_after_each_change() {
    let none = fnv1a(&[]);
    let start = 50 + usec_to_ticks(100);
    let opened = [[7; 128].as_slice(), &[8, 9]].concat();
    let read = fnv1a(&opened);
    let taken = fnv1a(&[opened.as_slice(), &[1, 2, 3]].concat());
    let rows = [
        [11, 0, start, 0, 0, 0, none, 0, 0, 0],
        [11, 1, 0, 0, 0, 0, read, 0, 0, 0],
        [11, 2, 900, 0x100, 0, 0, read, 0, 0, 0],
        [11, 1, 0, 0, 0x100, 3, taken, 0, 0, 0],
        [11, 1, 0, 0, 0x100, 3, taken, 1, 1, 6],
        [11, 2, 1_900, 0x140, 0x100, 3, taken, 1, 1, 6],
    ];
    for (count, values) in (1..).zip(rows) {
        let state = state(changes().into_iter().take(count));
        assert_eq!(state.sync_term(), golden(values), "after {count} changes");
    }
    let mut state = state(changes());
    state.apply(SegmentChange::MailboxRead(11));
    let values = [11, 2, 1_900, 0x140, 0x100, 3, taken, 1, 0, 0];
    assert_eq!(state.sync_term(), golden(values));
    state.apply(SegmentChange::StatusCleared { spe: 11, bits: 3 });
    let values = [11, 2, 1_900, 0x140, 0x100, 3, taken, 0, 0, 0];
    assert_eq!(state.sync_term(), golden(values));
    state.apply(SegmentChange::Ended(11));
    assert_eq!(state.sync_term(), 0);
}

#[test]
fn the_group_state_term_adds_the_loads() {
    let mut group = SpeState::default();
    for change in changes() {
        group.apply(crate::group::spe::SpeChange::Segment(change));
    }
    assert_eq!(group.sync_term(), state(changes()).sync_term());
}

#[test]
fn the_load_with_the_earliest_step_is_next() {
    let mut state = state(changes());
    let mut early = SegmentLoad::started(&call(12), 0);
    early.step = SegmentStep::Open(GuestTicks::new(1_899));
    state.apply(SegmentChange::Started(Box::new(early)));
    let next = |state: &SegmentLoadState| state.next().map(|(due, load)| (due.raw(), load.spe));
    assert_eq!(next(&state), Some((1_899, 12)));
    let mut late = SegmentLoad::started(&call(12), 0);
    late.step = SegmentStep::Open(GuestTicks::new(1_900));
    state.apply(SegmentChange::Started(Box::new(late)));
    assert_eq!(next(&state), Some((1_900, 11)));
}
