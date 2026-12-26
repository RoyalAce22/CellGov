use super::*;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{CLOSE_DEVICE, OPEN_DEVICE};
use cellgov_time::GuestTicks;

const ADDRESS_R3: u64 = 0x4_FFFF_FFEF;
const ABSENT_R3: u64 = 0x4_FFFF_FFFA;
const HELD_R3: u64 = 0x4_FFFF_FFF9;
const R6_R3: u64 = 0x8_FFFF_FFEF;
const FULL_R3: u64 = 0xFFFF_FFFE;

const BROADCAST: u64 = 0xFFFF_FFFF_FFFF;

/// The first of 33 consecutive group addresses.
const FIRST: u64 = 0x0100_5E00_0001;

/// Sends `number` with r3 to r6, and gives its r3.
fn send(hv: &mut Hypervisor, number: u64, registers: [u64; 4]) -> u64 {
    let mut inputs = [0; 8];
    inputs[..4].copy_from_slice(&registers);
    let call = HypercallRequest {
        unit: UnitId::new(0),
        number,
        inputs,
        pc: 0x8000_0000_000A_57C8,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(40_000),
        time_base: 0,
    };
    match hv.dispatch(&call) {
        HypercallDisposition::Answered(answer) => {
            assert_eq!(
                answer.outputs(),
                Some([0; 7]),
                "hypercall {number} {registers:x?}"
            );
            answer.r3
        }
        HypercallDisposition::Refused(refusal) => {
            panic!("hypercall {number} {registers:x?}: {refusal:?}")
        }
    }
}

fn add_call(hv: &mut Hypervisor, address: u64, r6: u64) -> u64 {
    send(hv, NET_ADD_MULTICAST_ADDRESS, [1, 0, address, r6])
}

fn remove_call(hv: &mut Hypervisor, address: u64, r6: u64) -> u64 {
    send(hv, NET_REMOVE_MULTICAST_ADDRESS, [1, 0, address, r6])
}

fn opened() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    assert_eq!(send(&mut hv, OPEN_DEVICE, [1, 0, 0, 0]), 0);
    hv
}

fn list(hv: &Hypervisor) -> &MulticastList {
    hv.groups().network().multicast_list()
}

/// - [OFW-4.93 lv1 a:0x243350-0x243370] refuses the address of an add.
/// - [OFW-4.93 lv1 a:0x307400-0x307414] refuses the r6 of an add before r5.
/// - [OFW-4.93 lv1 a:0x243044-0x24308C] refuses the address of a removal.
/// - [OFW-4.93 lv1 a:0x3078A4-0x3078B8] refuses the r6 of a removal.
#[test]
fn an_address_outside_the_group_addresses_or_an_r6_above_1_fails_with_no_change() {
    let mut hv = opened();
    let empty = hv.clone();
    let cases = [
        (0, 0, ADDRESS_R3),
        (0x0200_0000_0001, 0, ADDRESS_R3),
        (0xFEFF_FFFF_FFFF, 0, ADDRESS_R3),
        (0x0001_0100_5E00_0001, 0, ADDRESS_R3),
        (u64::MAX, 0, ADDRESS_R3),
        (0, 2, R6_R3),
        (FIRST, 1 << 32, R6_R3),
        (FIRST, u64::MAX, R6_R3),
    ];
    assert_eq!(cases.len(), 8);
    for number in [NET_ADD_MULTICAST_ADDRESS, NET_REMOVE_MULTICAST_ADDRESS] {
        for (address, r6, r3) in cases {
            assert_eq!(
                send(&mut hv, number, [1, 0, address, r6]),
                r3,
                "hypercall {number} address {address:#x} r6 {r6:#x}"
            );
            assert_eq!(
                hv, empty,
                "hypercall {number} address {address:#x} r6 {r6:#x}"
            );
        }
    }
    assert_eq!(remove_call(&mut hv, BROADCAST, 0), ADDRESS_R3);
    assert_eq!(hv, empty);
}

/// - [OFW-4.93 lv1 a:0x2433A4-0x2433EC] stores in the first free slot.
/// - [OFW-4.93 lv1 a:0x2433D0-0x2433D8] fails for a full list.
/// - [OFW-4.93 lv1 a:0x243380-0x24338C] accepts a broadcast before the slot search.
#[test]
fn the_list_takes_32_addresses_in_slot_order_and_never_the_broadcast_address() {
    let mut hv = opened();
    let addresses: Vec<u64> = (FIRST..).take(32).collect();
    for &address in &addresses {
        assert_eq!(add_call(&mut hv, address, 0), 0, "{address:#x}");
        assert_eq!(add_call(&mut hv, address, 0), HELD_R3, "{address:#x}");
        assert_eq!(add_call(&mut hv, BROADCAST, 0), 0, "{address:#x}");
    }
    assert_eq!(list(&hv).slots(), addresses);
    let full = hv.clone();
    assert_eq!(add_call(&mut hv, FIRST + 32, 0), FULL_R3);
    assert_eq!(add_call(&mut hv, FIRST + 31, 0), HELD_R3);
    assert_eq!(hv, full);
}

/// - [OFW-4.93 lv1 a:0x2430D0-0x2430DC] frees the slot of the address.
/// - [OFW-4.93 lv1 a:0x2430C0-0x2430C8] fails for an address in no slot.
/// - [OFW-4.93 lv1 a:0x2433A4-0x2433CC] searches past a free slot.
#[test]
fn a_removal_frees_one_slot_and_an_address_held_after_it_is_a_duplicate() {
    let mut hv = opened();
    let slots = |hv: &Hypervisor| list(hv).slots()[..3].to_vec();
    for address in [FIRST, FIRST + 1, FIRST + 2] {
        assert_eq!(add_call(&mut hv, address, 0), 0);
    }
    assert_eq!(remove_call(&mut hv, FIRST + 1, 0), 0);
    assert_eq!(slots(&hv), [FIRST, 0, FIRST + 2]);
    let freed = hv.clone();
    assert_eq!(remove_call(&mut hv, FIRST + 1, 0), ABSENT_R3);
    assert_eq!(add_call(&mut hv, FIRST + 2, 0), HELD_R3);
    assert_eq!(hv, freed);
    assert_eq!(add_call(&mut hv, FIRST + 3, 0), 0);
    assert_eq!(slots(&hv), [FIRST, FIRST + 3, FIRST + 2]);
}

/// - [OFW-4.93 lv1 a:0x242E84-0x242EAC] frees the slots and clears the mark.
/// - [OFW-4.93 lv1 a:0x243028-0x243038] fails a marked list before the address checks.
#[test]
fn a_marked_list_refuses_each_removal_until_an_r6_of_1_empties_it() {
    let mut hv = opened();
    let empty = hv.clone();
    for r5 in [0, u64::MAX] {
        assert_eq!(add_call(&mut hv, FIRST, 0), 0);
        assert_eq!(remove_call(&mut hv, r5, 1), 0);
        assert_eq!(hv, empty, "r5 {r5:#x}");

        assert_eq!(add_call(&mut hv, 0, 1), 0);
        let marked = hv.clone();
        for address in [FIRST, 0, BROADCAST, u64::MAX] {
            assert_eq!(
                remove_call(&mut hv, address, 0),
                ABSENT_R3,
                "address {address:#x}"
            );
            assert_eq!(hv, marked, "address {address:#x}");
        }
        assert_eq!(remove_call(&mut hv, r5, 1), 0);
        assert_eq!(hv, empty, "r5 {r5:#x}");
    }
}

/// - [OFW-4.93 lv1 a:0x243284-0x2432A8] frees the slots and sets the mark.
/// - [OFW-4.93 lv1 a:0x243374-0x24337C] stores nothing in a marked list.
/// - [OFW-4.93 lv1 a:0x23E024-0x23E044] destroys the list at the close.
/// - [OFW-4.93 lv1 a:0x242888-0x2428C4] makes an empty list at the open.
#[test]
fn an_r6_of_1_matches_every_address_until_a_close_and_the_reopen_empties_the_list() {
    let mut hv = opened();
    let empty = MulticastList::default();
    for all_r5 in [0, u64::MAX] {
        assert_eq!(list(&hv), &empty);
        assert_eq!(add_call(&mut hv, FIRST, 0), 0);
        assert_eq!(add_call(&mut hv, all_r5, 1), 0);
        assert!(list(&hv).matches_all());
        assert_eq!(list(&hv).slots(), [0; 32]);
        let marked = hv.clone();
        assert_eq!(add_call(&mut hv, FIRST, 0), 0);
        assert_eq!(add_call(&mut hv, 0, 0), ADDRESS_R3);
        assert_eq!(hv, marked);

        assert_eq!(send(&mut hv, CLOSE_DEVICE, [1, 0, 0, 0]), 0);
        assert_eq!(list(&hv), &empty);
        assert_eq!(send(&mut hv, OPEN_DEVICE, [1, 0, 0, 0]), 0);
    }
    assert_eq!(list(&hv), &empty);
    assert_eq!(add_call(&mut hv, FIRST, 0), 0);
    assert_eq!(send(&mut hv, CLOSE_DEVICE, [1, 0, 0, 0]), 0);
    assert_eq!(send(&mut hv, OPEN_DEVICE, [1, 0, 0, 0]), 0);
    assert_eq!(list(&hv), &empty);
}
