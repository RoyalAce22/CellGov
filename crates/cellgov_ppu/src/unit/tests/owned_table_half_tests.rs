//! A table search reads a page table entry group one half at a time, so
//! a device-owned byte stops the search only in a half the search reads.
//!
//! [CBE-Handbook p:87 s:4.2.6.4] The search reads PTEs 0, 2, 4 and 6 of a group, and it requests PTEs 1, 3, 5 and 7 only when the even half holds no match.

use super::*;
use crate::fault_codes::{FAULT_CHECKSTOP, FAULT_DEVICE_OWNED_TABLE};

/// The primary group of page [`PAGE`] of the segment.
const PAGE_GROUP: u64 = HTAB + ((VSID ^ PAGE) & 0x7FF) * 128;

/// Memory with the code page mapped, the entry of page [`PAGE`] in slot
/// `slot` of its primary group, and a device that owns the 8 bytes from
/// real `owned`.
fn half_memory(slot: u64, owned: u64) -> GuestMemory {
    let mut mem = GuestMemory::new(0x8_0000);
    map_page(&mut mem, 0, CODE_RA);
    let entry = PAGE_GROUP + slot * 16;
    put(&mut mem, entry, &((VSID << 12) | 1).to_be_bytes());
    put(
        &mut mem,
        entry + 8,
        &(DATA_RA | PP_READ_WRITE).to_be_bytes(),
    );
    put(&mut mem, CODE_RA, &LWZ.to_be_bytes());
    mem.declare_unmodelled(SPAN, 0x1000).unwrap();
    let word = RegisterWord::known(owned as u32);
    mem.declare_registers(&[(SPAN, word)], refuse).unwrap();
    mem.declare_register_owner(SPAN, at_word).unwrap();
    mem
}

#[test]
fn a_match_in_the_even_half_does_not_read_an_owned_byte_of_the_odd_half() {
    // Slot 1 holds the owned bytes; the entry is in slot 0.
    let mem = half_memory(0, PAGE_GROUP + 0x10);
    assert_eq!(
        mem.owned_in(PAGE_GROUP, 128).map(|(ra, _)| ra),
        Some(PAGE_GROUP + 0x10)
    );
    let (r, _, unit) = run(kernel_unit(), &mem, PAGE_EA);
    assert_eq!(stop(&r), (None, None, None, None));
    assert_eq!(unit.state().gpr[4], 0);
    assert_eq!(unit.state().pc, SEGMENT + 4);
}

#[test]
fn a_search_with_no_match_in_the_even_half_stops_at_an_owned_byte_of_the_odd_half() {
    // The entry is in slot 1, and slot 3 holds the owned bytes.
    let mem = half_memory(1, PAGE_GROUP + 0x30);
    let (r, effects, unit) = run(kernel_unit(), &mem, PAGE_EA);
    assert_eq!(
        stop(&r),
        (
            Some(FaultKind::Guest(FAULT_DEVICE_OWNED_TABLE)),
            None,
            Some(PAGE_GROUP + 0x30),
            None
        )
    );
    assert_eq!(effects, Vec::new());
    assert_eq!(unit.state().pc, SEGMENT);
}

#[test]
fn a_match_in_the_odd_half_does_not_hide_an_owned_byte_of_the_even_half() {
    // Slot 2 holds the owned bytes; the entry is in slot 1.
    let mem = half_memory(1, PAGE_GROUP + 0x20);
    let (r, effects, unit) = run(kernel_unit(), &mem, PAGE_EA);
    assert_eq!(
        stop(&r),
        (
            Some(FaultKind::Guest(FAULT_DEVICE_OWNED_TABLE)),
            None,
            Some(PAGE_GROUP + 0x20),
            None
        )
    );
    assert_eq!(effects, Vec::new());
    assert_eq!(unit.state().pc, SEGMENT);
}

#[test]
fn an_even_half_that_no_storage_holds_checkstops_though_a_device_owns_a_byte_of_the_odd_half() {
    // The memory ends after slot 3 of the group, so slot 4 is not held.
    let mut mem = GuestMemory::new(PAGE_GROUP as usize + 0x40);
    map_page(&mut mem, 0, CODE_RA);
    put(&mut mem, CODE_RA, &LWZ.to_be_bytes());
    mem.declare_unmodelled(SPAN, 0x1000).unwrap();
    let word = RegisterWord::known((PAGE_GROUP + 0x10) as u32);
    mem.declare_registers(&[(SPAN, word)], refuse).unwrap();
    mem.declare_register_owner(SPAN, at_word).unwrap();
    assert_eq!(
        mem.owned_in(PAGE_GROUP, 128).map(|(ra, _)| ra),
        Some(PAGE_GROUP + 0x10)
    );
    let (r, _, _) = run(kernel_unit(), &mem, PAGE_EA);
    assert_eq!(
        stop(&r),
        (Some(FaultKind::Guest(FAULT_CHECKSTOP)), None, None, None)
    );
}
