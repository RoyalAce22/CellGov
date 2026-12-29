//! The words that lv1's reset gives, and the marks that a change of a
//! channel moves.
//!
//! Facts: `hw.spu.area_reset.channel_counts`, `hw.spu.area_reset.channel_data`.

use super::*;
use cellgov_ps3_abi::hw::spu::{
    event, MFC_WR_MSSYNC_REQ, SPU_RD_SIG_NOTIFY_1, SPU_RD_SIG_NOTIFY_2,
};

fn state() -> SpuState {
    let mut state = SpuState::new();
    state.enter_area();
    state
}

/// The channels below 32 whose `port` no source gives.
fn unsourced(state: &SpuState, port: fn(u8) -> ChannelPort) -> Vec<u8> {
    (0..32).filter(|&ch| !state.has_source(port(ch))).collect()
}

#[test]
fn a_new_area_gives_only_the_words_that_the_reset_stores() {
    let state = state();
    let counts = [
        MFC_WR_MSSYNC_REQ,
        MFC_RD_LIST_STALL_STAT,
        MFC_RD_ATOMIC_STAT,
    ];
    let data = [
        SPU_RD_EVENT_STAT,
        SPU_RD_SIG_NOTIFY_1,
        SPU_RD_SIG_NOTIFY_2,
        SPU_RD_DEC,
        MFC_RD_TAG_STAT,
        SPU_RD_IN_MBOX,
    ];
    assert_eq!(unsourced(&state, Count), counts);
    assert_eq!(unsourced(&state, Data), data);
    assert_eq!(state.unsourced_events(), event::ALL);
    // An SPU behind no area gives each word.
    let state = SpuState::new();
    assert_eq!(unsourced(&state, Count), [0u8; 0]);
    assert_eq!(unsourced(&state, Data), [0u8; 0]);
    assert_eq!(state.unsourced_events(), 0);
}

#[test]
fn an_entry_gives_the_word_of_its_channel_only_while_the_channel_holds_it() {
    type Hold = fn(&mut SpuState, bool);
    let rows: [(ChannelPort, Hold); 5] = [
        (Count(SPU_RD_EVENT_STAT), |s, on| {
            s.channels.event_count = on
        }),
        (Count(MFC_RD_LIST_STALL_STAT), |s, on| {
            s.channels.list_stall_status = u32::from(on);
        }),
        (Count(MFC_RD_ATOMIC_STAT), |s, on| {
            s.channels.atomic_status_ready = on;
        }),
        (Data(MFC_RD_TAG_STAT), |s, on| {
            s.channels.tag_status_read = on.then_some(0);
        }),
        (Data(SPU_RD_IN_MBOX), |s, on| {
            s.channels.in_mbox = vec![0; usize::from(on)];
        }),
    ];
    for (port, hold) in rows {
        let mut state = state();
        state.mark_channel(port, false);
        for held in [true, false] {
            hold(&mut state, held);
            assert_eq!(state.has_source(port), held, "{port:?}");
        }
    }
}

/// [CBEA p:147 s:9.11.1] the count is 1 after an enabled event occurs, and after a write of the mask or an acknowledgment that leaves an enabled event pending.
#[test]
fn the_event_count_keeps_its_source_while_no_enabled_event_is_open() {
    use event::{MS, S1, TM};
    // The steps, then the count, whether it has a source, and the events
    // that no source gives.
    type Step = fn(&mut SpuState);
    let rows: [(&str, &[Step], bool, bool, u32); 8] = [
        (
            "masked",
            &[|s| s.write_event_mask(0)],
            false,
            true,
            event::ALL,
        ),
        (
            "open",
            &[|s| s.write_event_mask(S1)],
            false,
            false,
            event::ALL,
        ),
        (
            "acknowledged, then enabled",
            &[|s| s.acknowledge_events(S1), |s| s.write_event_mask(S1)],
            false,
            true,
            event::ALL & !S1,
        ),
        (
            "an open event stays enabled at an acknowledgment",
            &[
                |s| s.write_event_mask(S1 | TM),
                |s| s.mark_channel(Count(SPU_RD_EVENT_STAT), true),
                |s| s.acknowledge_events(S1),
            ],
            false,
            false,
            event::ALL & !S1,
        ),
        (
            "raised, then enabled beside an open event",
            &[|s| s.raise_events(S1), |s| s.write_event_mask(S1 | TM)],
            true,
            true,
            event::ALL & !S1,
        ),
        (
            "a possible event that is disabled",
            &[
                |s| s.acknowledge_events(event::ALL),
                |s| s.note_possible_events(MS),
            ],
            false,
            true,
            MS,
        ),
        (
            "a possible event that is enabled",
            &[
                |s| s.acknowledge_events(event::ALL),
                |s| s.write_event_mask(MS),
                |s| s.note_possible_events(MS),
            ],
            false,
            false,
            MS,
        ),
        (
            "a possible event that is already pending",
            &[
                |s| s.acknowledge_events(event::ALL),
                |s| s.raise_events(MS),
                |s| s.note_possible_events(MS),
            ],
            false,
            true,
            0,
        ),
    ];
    for (name, steps, count, sourced, open) in rows {
        let mut state = state();
        steps.iter().for_each(|step| step(&mut state));
        let seen = (
            state.channels.event_count,
            state.has_source(Count(SPU_RD_EVENT_STAT)),
            state.unsourced_events(),
        );
        assert_eq!(seen, (count, sourced, open), "{name}");
    }
}

/// [CBEA p:150 s:9.11.1] the stall-and-notify event is set when the count of its channel changes from 0.
#[test]
fn a_list_stall_over_a_count_with_no_source_only_possibly_sets_sn() {
    for (given, pending, open) in [(true, event::SN, 0), (false, 0, event::SN)] {
        let mut state = state();
        state.acknowledge_events(event::ALL);
        state.mark_channel(Count(MFC_RD_LIST_STALL_STAT), given);
        state.channels.list_stall_status = 1;
        state.update_events();
        let seen = (state.channels.pending_events, state.unsourced_events());
        assert_eq!(seen, (pending, open), "given: {given}");
        // The stall gives the count, so the next one sets the event.
        state.channels.list_stall_status = 0;
        state.update_events();
        state.channels.list_stall_status = 2;
        state.update_events();
        let seen = (state.channels.pending_events, state.unsourced_events());
        assert_eq!(seen, (event::SN, 0), "given: {given}, again");
    }
    // An event of another channel leaves the count with no source.
    let mut state = state();
    state.acknowledge_events(event::ALL);
    let count = Count(MFC_RD_LIST_STALL_STAT);
    state.mark_channel(count, false);
    state.signals[0].pending = true;
    state.update_events();
    assert_ne!(state.channels.pending_events & event::S1, 0);
    let open = state.unsourced_events() & event::SN;
    assert_eq!((state.has_source(count), open), (false, 0));
}
