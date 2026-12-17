//! The bytes a device owns: the words of its register file name them, and
//! the memory refuses each load, store and host write that touches them.

use super::*;
use crate::{GuestAddr, PageSize, Region, StagedWrite, StagingMemory};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const FILE: u64 = SPAN.0 + 0x10;
const OWNED_AT: u64 = 0x1080;
const OWNED_LEN: u64 = 8;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).unwrap()
}

/// A rule that makes the record word the stored value.
fn take(words: &mut [RegisterWord], _: usize, store: RegisterStore, _: DmaView<'_>) -> bool {
    words[1] = RegisterWord::known(store.value);
    true
}

/// The bytes at the record word's value, `len` long, while that word is
/// known, and no byte while it has no known bit.
fn at_record_len(words: &[RegisterWord], len: u64) -> OwnedBytes {
    let w = words[1];
    match w.known {
        u32::MAX => OwnedBytes::Range(range(u64::from(w.value), len)),
        0 => OwnedBytes::Nothing,
        _ => OwnedBytes::Unnamed,
    }
}

/// The 8 bytes at the record word's value ([`at_record_len`]).
fn at_record(words: &[RegisterWord]) -> OwnedBytes {
    at_record_len(words, OWNED_LEN)
}

/// A memory whose register file has no owner yet.
fn unowned() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem.declare_registers_with_record(&[(FILE, RegisterWord::UNKNOWN)], 1, take, None)
        .unwrap();
    mem
}

fn memory() -> GuestMemory {
    let mut mem = unowned();
    mem.declare_register_owner(FILE, at_record).unwrap();
    mem
}

fn drain(mem: &mut GuestMemory, write: StagedWrite) -> Result<usize, MemError> {
    let mut staging = StagingMemory::new();
    staging.stage(write);
    let drained = staging.drain_into(mem);
    staging.clear();
    drained
}

/// A memory whose device owns `[OWNED_AT, OWNED_AT + OWNED_LEN)`, after a
/// register store names them.
fn owning() -> GuestMemory {
    let mut mem = memory();
    let store = StagedWrite::new(range(FILE, 4), &(OWNED_AT as u32).to_be_bytes());
    drain(&mut mem, store).unwrap();
    mem
}

#[test]
fn a_file_owns_no_byte_until_its_words_name_some() {
    let mem = memory();
    assert_eq!(mem.owned_in(0, 0x4000), None);
    assert!(mem.read(range(OWNED_AT, OWNED_LEN)).is_some());
}

#[test]
fn a_register_store_that_names_the_bytes_makes_the_device_own_them() {
    let mem = owning();
    assert_eq!(mem.owned_in(0, 0x4000), Some((OWNED_AT, FILE)));
    assert_eq!(
        mem.owned_in(OWNED_AT + 4, 0x100),
        Some((OWNED_AT + 4, FILE))
    );
    assert_eq!(mem.owned_in(OWNED_AT + OWNED_LEN, 0x100), None);
    assert_eq!(mem.owned_in(0, OWNED_AT), None);
}

#[test]
fn a_read_that_touches_an_owned_byte_is_refused_by_name() {
    let mem = owning();
    assert_eq!(
        mem.read_checked(range(OWNED_AT - 2, 4)).unwrap_err(),
        MemError::OwnedByDevice {
            addr: OWNED_AT,
            real: FILE,
            owners: 1
        }
    );
    assert!(mem.read(range(OWNED_AT + OWNED_LEN - 1, 2)).is_none());
    assert!(mem.read(range(OWNED_AT - 4, 4)).is_some());
    assert!(mem.read(range(OWNED_AT + OWNED_LEN, 4)).is_some());
}

#[test]
fn a_direct_write_that_touches_an_owned_byte_lands_nothing() {
    let mut mem = owning();
    let before = mem.content_hash();
    assert_eq!(
        mem.apply_commit(range(OWNED_AT + 6, 4), &[1; 4]),
        Err(MemError::OwnedByDevice {
            addr: OWNED_AT + 6,
            real: FILE,
            owners: 1
        })
    );
    assert_eq!(mem.content_hash(), before);
    mem.apply_commit(range(OWNED_AT + OWNED_LEN, 4), &[1; 4])
        .unwrap();
}

#[test]
fn the_file_cannot_settle_a_host_write_of_an_owned_byte() {
    let mem = owning();
    assert_eq!(
        mem.unsettled_by(&[range(0x100, 4), range(OWNED_AT, 1)], &[]),
        Some(FILE)
    );
    assert_eq!(mem.unsettled_by(&[range(OWNED_AT - 1, 1)], &[]), None);
}

/// Drain `writes` as one staging batch.
fn drain_batch(mem: &mut GuestMemory, writes: &[StagedWrite]) -> Result<usize, MemError> {
    let mut staging = StagingMemory::new();
    for write in writes {
        staging.stage(write.clone());
    }
    let drained = staging.drain_into(mem);
    staging.clear();
    drained
}

#[test]
fn a_staged_write_that_touches_an_owned_byte_is_refused_by_name() {
    let store = || StagedWrite::new(range(FILE, 4), &(OWNED_AT as u32).to_be_bytes());
    let write = || StagedWrite::new(range(OWNED_AT + 2, 2), &[0xAA; 2]);
    let refused = Err(MemError::OwnedByDevice {
        addr: OWNED_AT + 2,
        real: FILE,
        owners: 1,
    });
    // Each case drains its batches in order; the last batch gives the result.
    type Case = (&'static str, Vec<Vec<StagedWrite>>, Result<usize, MemError>);
    let cases: [Case; 3] = [
        (
            "store_then_write_in_one_batch",
            vec![vec![store(), write()]],
            refused,
        ),
        (
            "store_then_write_in_two_batches",
            vec![vec![store()], vec![write()]],
            refused,
        ),
        (
            "write_then_store_in_one_batch",
            vec![vec![write(), store()]],
            Ok(2),
        ),
    ];
    for (name, batches, expected) in cases {
        let mut mem = memory();
        let (last, earlier) = batches.split_last().unwrap();
        for batch in earlier {
            drain_batch(&mut mem, batch).unwrap();
        }
        let before = mem.content_hash();
        let drained = drain_batch(&mut mem, last);
        assert_eq!(drained, expected, "{name}");
        if drained.is_err() {
            assert_eq!(mem.content_hash(), before, "{name}");
        }
    }
}

#[test]
fn the_region_views_leave_out_the_owned_bytes() {
    let mem = owning();
    let views: Vec<(u64, u64, u64)> = mem
        .region_views()
        .map(|v| (v.base, v.real, v.bytes.len() as u64))
        .collect();
    assert_eq!(
        views,
        [
            (0, 0, OWNED_AT),
            (
                OWNED_AT + OWNED_LEN,
                OWNED_AT + OWNED_LEN,
                0x4000 - OWNED_AT - OWNED_LEN
            ),
        ]
    );
}

#[test]
fn owned_bytes_at_the_start_of_a_region_leave_one_view() {
    let mut mem = memory();
    let store = StagedWrite::new(range(FILE, 4), &0u32.to_be_bytes());
    drain(&mut mem, store).unwrap();
    let views: Vec<(u64, u64)> = mem
        .region_views()
        .map(|v| (v.base, v.bytes.len() as u64))
        .collect();
    assert_eq!(views, [(OWNED_LEN, 0x4000 - OWNED_LEN)]);
}

/// Store `at` in the record word of the file at `file`.
fn name_bytes(mem: &mut GuestMemory, file: u64, at: u64) {
    let store = StagedWrite::new(range(file, 4), &(at as u32).to_be_bytes());
    drain(mem, store).unwrap();
}

#[test]
fn owned_bytes_at_the_end_of_a_region_leave_one_view() {
    let mut mem = memory();
    name_bytes(&mut mem, FILE, 0x4000 - OWNED_LEN);
    let views: Vec<(u64, u64)> = mem
        .region_views()
        .map(|v| (v.base, v.bytes.len() as u64))
        .collect();
    assert_eq!(views, [(0, 0x4000 - OWNED_LEN)]);
}

#[test]
fn the_owned_bytes_of_two_files_leave_three_views_whatever_the_declaration_order() {
    const OTHER_FILE: u64 = SPAN.0 + 0x20;
    const HIGH_AT: u64 = 0x2000;
    let mut mem = memory();
    mem.declare_registers_with_record(&[(OTHER_FILE, RegisterWord::UNKNOWN)], 1, take, None)
        .unwrap();
    mem.declare_register_owner(OTHER_FILE, at_record).unwrap();
    name_bytes(&mut mem, FILE, HIGH_AT);
    name_bytes(&mut mem, OTHER_FILE, OWNED_AT);
    assert_eq!(mem.owned_in(0, 0x4000), Some((OWNED_AT, OTHER_FILE)));
    assert_eq!(mem.owned_in(HIGH_AT, 1), Some((HIGH_AT, FILE)));
    let views: Vec<(u64, u64)> = mem
        .region_views()
        .map(|v| (v.base, v.bytes.len() as u64))
        .collect();
    assert_eq!(
        views,
        [
            (0, OWNED_AT),
            (OWNED_AT + OWNED_LEN, HIGH_AT - OWNED_AT - OWNED_LEN),
            (HIGH_AT + OWNED_LEN, 0x4000 - HIGH_AT - OWNED_LEN),
        ]
    );
}

#[test]
fn an_owner_declared_over_words_that_name_bytes_owns_them_at_once() {
    let mut mem = unowned();
    name_bytes(&mut mem, FILE, OWNED_AT);
    assert_eq!(mem.owned_in(0, 0x4000), None);
    mem.declare_register_owner(FILE, at_record).unwrap();
    assert_eq!(mem.owned_in(0, 0x4000), Some((OWNED_AT, FILE)));
}

#[test]
fn a_reset_for_reuse_ends_the_ownership() {
    let mut mem = owning();
    mem.reset_for_reuse();
    assert_eq!(mem.owned_in(0, 0x4000), None);
    assert_eq!(mem.region_views().count(), 1);
}

#[test]
fn an_owner_for_an_address_with_no_register_word_is_refused() {
    let mut mem = memory();
    assert_eq!(
        mem.declare_register_owner(FILE + 4, at_record),
        Err(MemError::NoRegisterWord { real: FILE + 4 })
    );
}

/// The empty range at the record word's value ([`at_record_len`]).
fn empty_at_record(words: &[RegisterWord]) -> OwnedBytes {
    at_record_len(words, 0)
}

#[test]
fn an_empty_access_inside_the_owned_bytes_touches_no_owned_byte() {
    let mem = owning();
    assert_eq!(mem.owned_in(OWNED_AT + 4, 0), None);
    assert!(mem.read_checked(range(OWNED_AT + 4, 0)).is_ok());
    assert_eq!(mem.owned_in(OWNED_AT + 4, 1), Some((OWNED_AT + 4, FILE)));
}

#[test]
fn an_owner_that_names_an_empty_range_owns_no_byte() {
    let mut mem = memory();
    mem.declare_register_owner(FILE, empty_at_record).unwrap();
    let store = StagedWrite::new(range(FILE, 4), &(OWNED_AT as u32).to_be_bytes());
    drain(&mut mem, store).unwrap();
    assert_eq!(mem.owned_in(OWNED_AT - 4, 8), None);
    assert_eq!(mem.region_views().count(), 1);
}
