use super::*;

/// The multicast list has 4 slots [OFW-4.93 lv1 a:0x2448F4-0x2448FC], so
/// the slot 4 is the first one past its end. The unicast list has a slot 4.
fn slot_4_of(list: WakeList) -> WakeAddresses {
    let mut addresses = WakeAddresses::default();
    addresses.apply(
        list,
        WakeListChange::SlotSet {
            slot: 4,
            address: 0x0100_5E00_0001,
        },
    );
    addresses
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "no slot 4 in the Multicast list")]
fn a_slot_past_the_end_of_its_list_is_a_debug_assertion() {
    slot_4_of(WakeList::Multicast);
}

#[cfg(not(debug_assertions))]
#[test]
fn a_slot_past_the_end_of_its_list_changes_neither_list_in_release() {
    assert_eq!(slot_4_of(WakeList::Multicast), WakeAddresses::default());
    assert_ne!(slot_4_of(WakeList::Unicast), WakeAddresses::default());
}
