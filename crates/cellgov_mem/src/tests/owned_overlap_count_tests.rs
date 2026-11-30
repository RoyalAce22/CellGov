//! A refusal at a byte that two register files own names the lowest file
//! and counts both owners.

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
fn owner_count_is_two_in_the_overlap_one_beside_it_and_zero_past_both() {
    let mem = owning(0x1080, 0x1084);
    assert_eq!(mem.owner_count(0x1084), 2);
    assert_eq!(mem.owner_count(0x1087), 2);
    assert_eq!(mem.owner_count(0x1080), 1);
    assert_eq!(mem.owner_count(0x1088), 1);
    assert_eq!(mem.owner_count(0x108C), 0);
}

#[test]
fn a_read_of_the_overlap_names_the_lowest_file_and_two_owners() {
    let mem = owning(0x1084, 0x1080);
    assert_eq!(
        mem.read_checked(range(0x1084, 4)).unwrap_err(),
        MemError::OwnedByDevice {
            addr: 0x1084,
            real: FILE_A,
            owners: 2
        }
    );
    assert_eq!(
        mem.read_checked(range(0x1080, 4)).unwrap_err(),
        MemError::OwnedByDevice {
            addr: 0x1080,
            real: FILE_B,
            owners: 1
        }
    );
}

#[test]
fn a_direct_write_of_the_overlap_counts_both_owners() {
    let mut mem = owning(0x1080, 0x1084);
    assert_eq!(
        mem.apply_commit(range(0x1086, 2), &[1; 2]),
        Err(MemError::OwnedByDevice {
            addr: 0x1086,
            real: FILE_A,
            owners: 2
        })
    );
}

#[test]
fn a_staged_write_of_the_overlap_counts_both_owners() {
    let mut mem = owning(0x1080, 0x1084);
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(0x1085, 2), &[0xAA; 2]));
    let drained = staging.drain_into(&mut mem);
    staging.clear();
    assert_eq!(
        drained,
        Err(MemError::OwnedByDevice {
            addr: 0x1085,
            real: FILE_A,
            owners: 2
        })
    );
}

#[test]
fn an_access_that_reaches_the_overlap_after_one_owner_byte_counts_one_owner() {
    let mut mem = owning(0x1084, 0x1080);
    let refused = || -> Result<(), MemError> {
        Err(MemError::OwnedByDevice {
            addr: 0x1082,
            real: FILE_B,
            owners: 1,
        })
    };
    assert_eq!(mem.read_checked(range(0x1082, 8)).map(|_| ()), refused());
    assert_eq!(mem.apply_commit(range(0x1082, 8), &[1; 8]), refused());
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(0x1082, 8), &[0xAA; 8]));
    let drained = staging.drain_into(&mut mem).map(|_| ());
    staging.clear();
    assert_eq!(drained, refused());
}
