//! The line of a register file: the memory reads it from the words that
//! the last commit installed, in the order of the file's lowest word.

use super::*;
use crate::{GuestAddr, PageSize, Region, StagedWrite, StagingMemory};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const LOW_FILE: u64 = SPAN.0 + 0x100;
const HIGH_FILE: u64 = SPAN.0 + 0x10;

fn range(addr: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), 4).unwrap()
}

/// A rule that makes the word the stored value.
fn take(words: &mut [RegisterWord], index: usize, store: RegisterStore, _: DmaView<'_>) -> bool {
    words[index] = RegisterWord::known(store.value);
    true
}

/// Low when the first word is a known 0, high when it is a known
/// non-zero value, unknown otherwise.
fn first_word(words: &[RegisterWord]) -> Line {
    match words[0] {
        w if w.known != u32::MAX => Line::Unknown,
        w if w.value == 0 => Line::Low,
        _ => Line::High,
    }
}

fn memory() -> GuestMemory {
    let mut mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap();
    mem.declare_unmodelled(SPAN.0, SPAN.1).unwrap();
    mem
}

fn drain(mem: &mut GuestMemory, addr: u64, value: u32) -> Result<usize, MemError> {
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range(addr), &value.to_be_bytes()));
    let drained = staging.drain_into(mem);
    staging.clear();
    drained
}

#[test]
fn each_line_is_reported_in_the_order_of_its_files_lowest_word() {
    let mut mem = memory();
    mem.declare_registers_with_line(
        &[
            (LOW_FILE + 4, RegisterWord::known(0)),
            (LOW_FILE, RegisterWord::UNKNOWN),
        ],
        0,
        take,
        None,
        first_word,
    )
    .unwrap();
    mem.declare_registers(&[(SPAN.0 + 0x200, RegisterWord::known(1))], take)
        .unwrap();
    mem.declare_registers_with_line(
        &[(HIGH_FILE, RegisterWord::known(5))],
        0,
        take,
        None,
        first_word,
    )
    .unwrap();
    assert_eq!(
        mem.register_lines(),
        [(HIGH_FILE, Line::High), (LOW_FILE, Line::Low)]
    );
}

#[test]
fn a_line_follows_the_words_that_each_commit_installs() {
    let mut mem = memory();
    mem.declare_registers_with_line(
        &[(HIGH_FILE, RegisterWord::UNKNOWN)],
        0,
        take,
        None,
        first_word,
    )
    .unwrap();
    assert_eq!(mem.register_lines(), [(HIGH_FILE, Line::Unknown)]);
    assert_eq!(drain(&mut mem, HIGH_FILE, 3), Ok(1));
    assert_eq!(mem.register_lines(), [(HIGH_FILE, Line::High)]);
    assert_eq!(drain(&mut mem, HIGH_FILE, 0), Ok(1));
    assert_eq!(mem.register_lines(), [(HIGH_FILE, Line::Low)]);
}

/// A rule that keeps the stored value in the record word.
fn keep_in_record(
    words: &mut [RegisterWord],
    _: usize,
    store: RegisterStore,
    _: DmaView<'_>,
) -> bool {
    words[1] = RegisterWord::known(store.value);
    true
}

/// Low when the record word is a known 0, high when it is a known
/// non-zero value, unknown otherwise.
fn record_word(words: &[RegisterWord]) -> Line {
    match words[1] {
        w if w.known != u32::MAX => Line::Unknown,
        w if w.value == 0 => Line::Low,
        _ => Line::High,
    }
}

#[test]
fn a_line_reads_the_record_words_after_the_words_of_its_file() {
    let mut mem = memory();
    mem.declare_registers_with_line(
        &[(HIGH_FILE, RegisterWord::UNKNOWN)],
        1,
        keep_in_record,
        None,
        record_word,
    )
    .unwrap();
    assert_eq!(mem.register_lines(), [(HIGH_FILE, Line::Unknown)]);
    assert_eq!(drain(&mut mem, HIGH_FILE, 5), Ok(1));
    assert_eq!(mem.register_lines(), [(HIGH_FILE, Line::High)]);
    assert_eq!(drain(&mut mem, HIGH_FILE, 0), Ok(1));
    assert_eq!(mem.register_lines(), [(HIGH_FILE, Line::Low)]);
}

#[test]
fn a_file_with_no_line_reports_nothing_and_hashes_as_before() {
    let mut plain = memory();
    plain
        .declare_registers(&[(HIGH_FILE, RegisterWord::known(5))], take)
        .unwrap();
    let mut lined = memory();
    lined
        .declare_registers_with_line(
            &[(HIGH_FILE, RegisterWord::known(5))],
            0,
            take,
            None,
            first_word,
        )
        .unwrap();
    assert!(plain.register_lines().is_empty());
    assert_eq!(lined.register_lines().len(), 1);
    assert_eq!(plain.content_hash(), lined.content_hash());
}
