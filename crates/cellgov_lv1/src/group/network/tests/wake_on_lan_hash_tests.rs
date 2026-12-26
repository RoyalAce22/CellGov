use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

fn state(changes: &[NetworkChange]) -> NetworkState {
    let mut state = NetworkState::default();
    for change in changes {
        state.apply(change.clone());
    }
    state
}

fn slot_set(list: WakeList, slot: usize, address: u64) -> NetworkChange {
    NetworkChange::WakeListChanged(list, AddressListChange::SlotSet { slot, address })
}

fn emptied(list: WakeList, matches_all: bool) -> NetworkChange {
    NetworkChange::WakeListChanged(list, AddressListChange::Emptied { matches_all })
}

#[test]
fn address_list_ip_address_and_dma_sync_term_lane_vector_golden() {
    // The unicast slots are the objects 0 to 15 and the unicast mark is 16.
    // The multicast slots are 17 to 20 and the multicast mark is 21.
    let wake = |object, value| {
        contribution(LaneIndex::new(236, object, 0, 0), 1)
            .wrapping_add(contribution(LaneIndex::new(236, object, 1, 0), value))
    };
    let cases = [
        (
            slot_set(WakeList::Unicast, 15, 0x0200_0000_0001),
            wake(15, 0x0200_0000_0001),
        ),
        (emptied(WakeList::Unicast, true), wake(16, 1)),
        (
            slot_set(WakeList::Multicast, 0, 0x0100_5E00_0001),
            wake(17, 0x0100_5E00_0001),
        ),
        (emptied(WakeList::Multicast, true), wake(21, 1)),
        (
            NetworkChange::IpAddressSet(0xC0A8_0002),
            contribution(LaneIndex::new(237, 0, 0, 0), 1)
                .wrapping_add(contribution(LaneIndex::new(237, 0, 1, 0), 0xC0A8_0002)),
        ),
        (
            NetworkChange::RxDmaStarted(0xC004_0000),
            contribution(LaneIndex::new(238, 0, 0, 0), 1)
                .wrapping_add(contribution(LaneIndex::new(238, 0, 1, 0), 0xC004_0000)),
        ),
        (
            NetworkChange::TxDmaStarted(0xC004_0020),
            contribution(LaneIndex::new(238, 1, 0, 0), 1)
                .wrapping_add(contribution(LaneIndex::new(238, 1, 1, 0), 0xC004_0020)),
        ),
        (
            NetworkChange::TxDmaQueued(0x1_C004_0040),
            contribution(LaneIndex::new(238, 2, 0, 0), 1)
                .wrapping_add(contribution(LaneIndex::new(238, 2, 1, 0), 0x1_C004_0040)),
        ),
        (
            NetworkChange::MulticastListChanged(AddressListChange::SlotSet {
                slot: 31,
                address: 0x3333_0000_0001,
            }),
            contribution(LaneIndex::new(239, 31, 0, 0), 1).wrapping_add(contribution(
                LaneIndex::new(239, 31, 1, 0),
                0x3333_0000_0001,
            )),
        ),
        (
            NetworkChange::MulticastListChanged(AddressListChange::Emptied { matches_all: true }),
            contribution(LaneIndex::new(239, 32, 0, 0), 1)
                .wrapping_add(contribution(LaneIndex::new(239, 32, 1, 0), 1)),
        ),
    ];
    assert_eq!(cases.len(), 10);
    let mut all = 0u128;
    for (change, term) in &cases {
        assert_eq!(
            state(std::slice::from_ref(change)).sync_term(),
            *term,
            "{change:?}"
        );
        all = all.wrapping_add(*term);
    }
    // The marks come first, because each one frees the slots of its list.
    let order = [1, 3, 9, 0, 2, 4, 5, 6, 7, 8].map(|index: usize| cases[index].0.clone());
    assert_eq!(state(&order).sync_term(), all);
}

#[test]
fn a_freed_slot_an_unmarked_list_and_an_address_of_0_add_no_term() {
    let freed = state(&[
        slot_set(WakeList::Unicast, 3, 5),
        slot_set(WakeList::Unicast, 3, 0),
        emptied(WakeList::Multicast, true),
        emptied(WakeList::Multicast, false),
        NetworkChange::IpAddressSet(7),
        NetworkChange::IpAddressSet(0),
    ]);
    assert_eq!(freed, NetworkState::default());
    assert_eq!(freed.sync_term(), 0);
}
