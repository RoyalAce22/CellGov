use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

fn torn_down() -> NetworkState {
    let mut state = NetworkState::default();
    state.apply(NetworkChange::TornDown);
    state
}

#[test]
fn torn_down_sync_term_lane_vector_golden() {
    // The list holds every nonzero lane of a torn-down state: the mask 0
    // that the teardown stored [OFW-4.93 lv1 a:0x23E048-0x23E060] and the
    // state word 3 [OFW-4.93 lv1 a:0x23E0F8-0x23E108].
    let mask = |field, value| contribution(LaneIndex::new(234, 0, field, 0), value);
    let word = |field, value| contribution(LaneIndex::new(235, 0, field, 0), value);
    let sum = [mask(0, 1), word(0, 1), word(1, 3)]
        .into_iter()
        .fold(0u128, u128::wrapping_add);
    assert_eq!(torn_down().sync_term(), sum);
}

#[test]
fn the_state_word_adds_its_own_term_and_a_set_up_removes_it() {
    let mut mask_0 = NetworkState::default();
    mask_0.apply(NetworkChange::InterruptMaskSet(0));
    let word = lanes::value_term(TORN_DOWN_SOURCE, 0, &TORN_DOWN_STATE_WORD);
    assert_ne!(word, 0);
    assert_eq!(
        torn_down().sync_term(),
        mask_0.sync_term().wrapping_add(word)
    );
    let mut set_up = torn_down();
    set_up.apply(NetworkChange::SetUp);
    assert_eq!(set_up.sync_term(), mask_0.sync_term());
    let mut first_open = NetworkState::default();
    first_open.apply(NetworkChange::SetUp);
    assert_eq!(first_open.sync_term(), 0);
}

#[test]
fn each_later_surface_is_newer_than_the_surface_before_it() {
    // A later surface has a pending stamp until the scheme's tag moves. Its
    // version is then newer than the version of the earlier surface.
    let stamp_of = |source: u8| {
        let surfaces: Vec<_> = GROUP
            .hashed_surfaces
            .iter()
            .filter(|surface| surface.source == Some(source))
            .collect();
        assert_eq!(surfaces.len(), 1, "source {source}");
        surfaces[0].stamp
    };
    // The later source, then the source before it.
    let cases = [
        (TORN_DOWN_SOURCE, INTERRUPT_MASK_SOURCE),
        (WAKE_ADDRESSES_SOURCE, TORN_DOWN_SOURCE),
        (IP_ADDRESS_SOURCE, TORN_DOWN_SOURCE),
        (DMA_SOURCE, TORN_DOWN_SOURCE),
        (MULTICAST_LIST_SOURCE, TORN_DOWN_SOURCE),
    ];
    assert_eq!(cases.len(), 5);
    for (source, before) in cases {
        let Stamp::Version(earlier) = stamp_of(before) else {
            panic!("source {source}: the surface of source {before} has no version");
        };
        let stamp = stamp_of(source);
        assert!(
            matches!(stamp, Stamp::Pending) || matches!(stamp, Stamp::Version(v) if v > earlier),
            "source {source}: {stamp:?} after version {earlier}"
        );
    }
    assert_eq!(TORN_DOWN_SOURCE, 235);
    assert_eq!(TORN_DOWN_STATE_WORD, 3);
}
