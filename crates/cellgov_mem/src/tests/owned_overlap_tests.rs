//! A byte that the owned ranges of two register files both hold has two
//! owners, and [`GuestMemory::owners_of`] names each of them.

use super::*;
use crate::{GuestAddr, PageSize, Region, StagedWrite, StagingMemory};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const FILE_A: u64 = SPAN.0 + 0x10;
const FILE_B: u64 = SPAN.0 + 0x100;
const OWNED_LEN: u64 = 8;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).unwrap()
}

/// A rule that makes the record word the stored value.
fn take(words: &mut [RegisterWord], _: usize, store: RegisterStore, _: DmaView<'_>) -> bool {
    words[1] = RegisterWord::known(store.value);
    true
}

/// The 8 bytes at the record word's value while that word is known, and no
/// byte while it has no known bit.
fn at_record(words: &[RegisterWord]) -> OwnedBytes {
    let w = words[1];
    match w.known {
        u32::MAX => OwnedBytes::Range(range(u64::from(w.value), OWNED_LEN)),
        0 => OwnedBytes::Nothing,
        _ => OwnedBytes::Unnamed,
    }
}

/// A memory in which file A owns the 8 bytes at `a` and file B owns the 8
/// bytes at `b`.
fn owning(a: u64, b: u64) -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    for (file, at) in [(FILE_A, a), (FILE_B, b)] {
        mem.declare_registers_with_record(&[(file, RegisterWord::UNKNOWN)], 1, take, None)
            .unwrap();
        mem.declare_register_owner(file, at_record).unwrap();
        let mut staging = StagingMemory::new();
        staging.stage(StagedWrite::new(range(file, 4), &(at as u32).to_be_bytes()));
        staging.drain_into(&mut mem).unwrap();
    }
    mem
}

#[test]
fn owners_of_names_both_files_at_a_byte_of_the_overlap() {
    let mem = owning(0x1080, 0x1084);
    assert_eq!(mem.owners_of(0x1084), vec![FILE_A, FILE_B]);
    assert_eq!(mem.owners_of(0x1087), vec![FILE_A, FILE_B]);
}

#[test]
fn owners_of_names_one_file_outside_the_overlap_and_none_past_both() {
    let mem = owning(0x1080, 0x1084);
    assert_eq!(mem.owners_of(0x1080), vec![FILE_A]);
    assert_eq!(mem.owners_of(0x1083), vec![FILE_A]);
    assert_eq!(mem.owners_of(0x1088), vec![FILE_B]);
    assert_eq!(mem.owners_of(0x108B), vec![FILE_B]);
    assert_eq!(mem.owners_of(0x108C), Vec::<u64>::new());
    assert_eq!(mem.owners_of(0x107F), Vec::<u64>::new());
}

#[test]
fn owners_of_orders_the_files_by_first_word_not_by_range_start() {
    let mem = owning(0x1084, 0x1080);
    assert_eq!(mem.owners_of(0x1085), vec![FILE_A, FILE_B]);
}

#[test]
fn owned_in_still_names_the_lowest_byte_with_one_owner() {
    let mem = owning(0x1084, 0x1080);
    assert_eq!(mem.owned_in(0x1084, 1), Some((0x1084, FILE_A)));
    assert_eq!(mem.owned_in(0, 0x4000), Some((0x1080, FILE_B)));
}
