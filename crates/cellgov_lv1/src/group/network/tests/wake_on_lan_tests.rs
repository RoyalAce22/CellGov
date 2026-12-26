use super::*;
use crate::identity::SYNTHETIC_CONSOLE_IDENTITY;

const ILLEGAL: u64 = 0xFFFF_FFEF;
const UNSUPPORTED: u64 = 0xFFFF_FFF0;
const HELD: u64 = 0xFFFF_FFF9;
const ABSENT: u64 = 0xFFFF_FFFA;
const FULL: u64 = 0xFFFF_FFFE;
const NO_PRIVILEGE: u64 = 0xFFFF_FFFD;

/// The broadcast address, which no list takes.
const BROADCAST: u64 = 0xFFFF_FFFF_FFFF;

/// One list with its selectors [OFW-4.93 lv1 a:0x24450C-0x24452C] and its
/// size [OFW-4.93 lv1 a:0x244860-0x244868]
/// [OFW-4.93 lv1 a:0x2448F4-0x2448FC].
struct ListCase {
    list: WakeList,
    add: u64,
    remove: u64,
    size: u64,
    /// The first of a run of legal addresses.
    first: u64,
}

const LISTS: [ListCase; 2] = [
    ListCase {
        list: WakeList::Unicast,
        add: 6,
        remove: 7,
        size: 16,
        first: 0x0200_0000_0001,
    },
    ListCase {
        list: WakeList::Multicast,
        add: 4,
        remove: 5,
        size: 4,
        first: 0x0100_5E00_0001,
    },
];

/// Sends request 5 to `state`, applies its change and gives its r3.
fn send(state: &mut NetworkState, selector: u64, address: u64, mode: u64) -> u64 {
    let (r3, change) = wake_on_lan(
        selector,
        address,
        mode,
        true,
        state,
        &SYNTHETIC_CONSOLE_IDENTITY,
    );
    if let Some(change) = change {
        state.apply(change);
    }
    r3
}

/// - Unicast: [OFW-4.93 lv1 a:0x244874-0x2448B0] adds, and
///   [OFW-4.93 lv1 a:0x244948-0x2449BC] and
///   [OFW-4.93 lv1 a:0x244A64-0x244A78] remove.
/// - Multicast: [OFW-4.93 lv1 a:0x244908-0x244944] adds, and
///   [OFW-4.93 lv1 a:0x2449C0-0x244A2C] and
///   [OFW-4.93 lv1 a:0x244A40-0x244A54] remove.
#[test]
fn an_address_goes_to_the_first_free_slot_of_its_list_until_the_list_is_full() {
    for case in LISTS {
        let mut state = NetworkState::default();
        let addresses: Vec<u64> = (case.first..).take(case.size as usize).collect();
        for &address in &addresses {
            assert_eq!(send(&mut state, case.add, address, 0), 0, "{address:#x}");
        }
        assert_eq!(state.wake_addresses().slots(case.list), addresses);
        let next = case.first + case.size;
        assert_eq!(send(&mut state, case.add, next, 0), FULL);
        assert_eq!(send(&mut state, case.add, addresses[1], 0), HELD);

        assert_eq!(send(&mut state, case.remove, addresses[0], 0), 0);
        assert_eq!(send(&mut state, case.remove, addresses[0], 0), ABSENT);
        assert_eq!(state.wake_addresses().slots(case.list)[0], 0);
        // The search passes the free slot before it finds the address.
        assert_eq!(send(&mut state, case.add, addresses[1], 0), HELD);
        assert_eq!(send(&mut state, case.add, next, 0), 0);
        assert_eq!(state.wake_addresses().slots(case.list)[0], next);
    }
}

/// - [OFW-4.93 lv1 a:0x244630-0x244654] and
///   [OFW-4.93 lv1 a:0x2447F0-0x244810] set the mark.
/// - [OFW-4.93 lv1 a:0x2445F4-0x244618] and
///   [OFW-4.93 lv1 a:0x24466C-0x244684] clear it.
/// - [OFW-4.93 lv1 a:0x244854-0x24485C] and
///   [OFW-4.93 lv1 a:0x2448E8-0x2448F0] take an add to a marked list with
///   no change.
#[test]
fn the_mode_1_frees_every_slot_and_marks_or_unmarks_its_list_alone() {
    for case in LISTS {
        let other = LISTS
            .iter()
            .find(|other| other.list != case.list)
            .expect("a second list");
        let mut state = NetworkState::default();
        assert_eq!(send(&mut state, case.add, case.first, 0), 0);
        assert_eq!(send(&mut state, other.add, other.first, 0), 0);
        // The mode 1 ignores the address.
        assert_eq!(send(&mut state, case.add, BROADCAST, 1), 0);
        let marked = state.clone();
        assert!(marked.wake_addresses().matches_all(case.list));
        assert!(marked
            .wake_addresses()
            .slots(case.list)
            .iter()
            .all(|&slot| slot == 0));
        assert!(!marked.wake_addresses().matches_all(other.list));
        assert_eq!(marked.wake_addresses().slots(other.list)[0], other.first);

        assert_eq!(send(&mut state, case.add, case.first, 0), 0);
        assert_eq!(send(&mut state, case.add, BROADCAST, 0), ILLEGAL);
        // The mark comes before the address check in a removal.
        assert_eq!(send(&mut state, case.remove, case.first, 0), ABSENT);
        assert_eq!(send(&mut state, case.remove, BROADCAST, 0), ABSENT);
        assert_eq!(state, marked);

        assert_eq!(send(&mut state, case.remove, 0, 1), 0);
        assert!(!state.wake_addresses().matches_all(case.list));
        assert_eq!(send(&mut state, case.remove, BROADCAST, 0), ILLEGAL);
        assert_eq!(send(&mut state, case.remove, case.first, 0), ABSENT);
    }
}

/// - Selector 0 and a selector above 8: [OFW-4.93 lv1 a:0x2444E8-0x2444EC]
///   and [OFW-4.93 lv1 a:0x244538].
/// - Selector 1: [OFW-4.93 lv1 a:0x244544-0x2445B4] and
///   [OFW-4.93 lv1 a:0x244730-0x244778].
/// - Selector 2: [OFW-4.93 lv1 a:0x2446CC-0x24472C] and
///   [OFW-4.93 lv1 a:0x24477C-0x2447B8].
/// - Selector 3: [OFW-4.93 lv1 a:0x24468C-0x2446C8] and
///   [OFW-4.93 lv1 a:0x2447BC-0x2447EC].
/// - Selector 4: [OFW-4.93 lv1 a:0x244530-0x244534].
/// - Selector 5: [OFW-4.93 lv1 a:0x24465C-0x244660].
/// - Selector 6: [OFW-4.93 lv1 a:0x244620-0x244624].
/// - Selector 7: [OFW-4.93 lv1 a:0x2445E4-0x2445E8].
/// - Selector 8: [OFW-4.93 lv1 a:0x2445B8-0x2445C4].
/// - An on case that fails: [OFW-4.93 lv1 a:0x244818].
#[test]
fn each_selector_without_a_list_change_gets_its_status() {
    let no_mac = ConsoleIdentity {
        mac_address: 0,
        ..SYNTHETIC_CONSOLE_IDENTITY
    };
    let mut addressed = NetworkState::default();
    addressed.apply(NetworkChange::IpAddressSet(0xC0A8_0002));
    let plain = NetworkState::default();
    let own = SYNTHETIC_CONSOLE_IDENTITY;
    // The selector, r8, the state, the identity and r3.
    let cases = [
        (0, 0, &plain, own, ILLEGAL),
        (1, 0, &plain, no_mac, 0),
        (1, 1, &plain, own, 0),
        (1, 1, &plain, no_mac, UNSUPPORTED),
        (1, 2, &plain, own, ILLEGAL),
        (2, 0, &plain, own, 0),
        (2, 1, &plain, own, UNSUPPORTED),
        (2, 1, &addressed, own, 0),
        (2, 2, &addressed, own, ILLEGAL),
        (3, 0, &plain, own, 0),
        (3, 1, &plain, own, 0),
        (3, 2, &plain, own, ILLEGAL),
        (4, 2, &plain, own, ILLEGAL),
        (5, 2, &plain, own, ILLEGAL),
        (6, 1 << 32, &plain, own, ILLEGAL),
        (7, u64::MAX, &plain, own, ILLEGAL),
        (8, 0, &plain, own, 0xFFFF_FFF6),
        (9, 0, &plain, own, ILLEGAL),
    ];
    assert_eq!(cases.len(), 18);
    for (selector, mode, state, identity, r3) in cases {
        assert_eq!(
            wake_on_lan(selector, 0x0200_0000_0001, mode, true, state, &identity),
            (r3, None),
            "selector {selector} mode {mode:#x} {identity:x?}"
        );
    }
}

/// [OFW-4.93 lv1 a:0x244F54-0x244F70] and
/// [OFW-4.93 lv1 a:0x245054-0x245058].
#[test]
fn a_partition_without_the_privilege_has_the_selectors_1_6_and_7_alone() {
    let passed: Vec<u64> = (0..=64)
        .filter(|&selector| {
            wake_on_lan(
                selector,
                0,
                0,
                false,
                &NetworkState::default(),
                &SYNTHETIC_CONSOLE_IDENTITY,
            ) != (NO_PRIVILEGE, None)
        })
        .collect();
    assert_eq!(passed, [1, 6, 7]);
}
