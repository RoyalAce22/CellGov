use super::inject_tests::injected;
use super::*;

#[test]
fn an_injection_over_shared_slots_joins_and_queues_the_copies_in_srr0_and_hsrr0() {
    let before = SlotSet::of([(8, 8), (-8, 8)]);
    let state = CtrState::lost_copies(1 << 3, &before);
    assert!(state.slots.lost.shares(&before));
    for (srr0, hsrr0) in [(true, false), (false, true)] {
        let copy = |lost: bool| if lost { Ctr::lost() } else { Ctr::default() };
        let copies = CtrState {
            srr0: copy(srr0),
            hsrr0: copy(hsrr0),
            ..state.clone()
        };
        let (after, queued) = injected(&state, &copies, &before);
        assert_eq!((after.srr0.lost, after.hsrr0.lost), (srr0, hsrr0));
        assert!(queued, "SRR0 {srr0}, HSRR0 {hsrr0}");
    }
}
