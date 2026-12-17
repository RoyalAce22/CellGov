//! The workers of `allocate_io_segment` and `release_io_segment` and the
//! segment of the kernel's call, held to the console captures of the
//! memory call table and of the segment table after boot.

use std::collections::BTreeMap;

use super::*;
use crate::lv1::call::{ALLOCATE_IO_SEGMENT, PUT_IOPTE, RELEASE_IO_SEGMENT};
use crate::lv1::device_bus::DMA_SEGMENTS_CAPTURE;
use crate::lv1::table::{table_entry, TableEntry, LIVE_TABLE_CAPTURE};

/// The memory call thunk [OFW-4.93 lv1 a:0x2C89CC], the live 4.93 table
/// entry of each memory call.
const MEMORY_CALL_THUNK: u32 = 0x2C89CC;

/// The TOC slots r2 - 8480 and r2 - 8488, with lv1's TOC at 0x35A038:
/// the locations of the address space count and of the address space
/// table [OFW-4.93 lv1 a:0x2D9D20] [OFW-4.93 lv1 a:0x2D9E1C].
const COUNT_TOC_SLOT: u64 = 0x35_7F18;
const TABLE_TOC_SLOT: u64 = 0x35_7F10;

/// The offset in an address space of its segment allocator
/// [OFW-4.93 lv1 a:0x2D953C], and in the allocator of its chunk array
/// [OFW-4.93 lv1 a:0x2DA09C].
const ALLOCATOR: u64 = 64;
const CHUNKS: u64 = 24;

/// The offset in an address space of the shift of its size
/// [OFW-4.93 lv1 a:0x2D8964].
const SIZE_SHIFT: u64 = 16;

/// The offsets in a chunk of its slot stride and slot base
/// [OFW-4.93 lv1 a:0x2DA0CC-0x2DA0D8], and of its bit words, where a set
/// bit marks a free segment and bit n of word 0 is segment n
/// [OFW-4.93 lv1 a:0x2CA3AC] [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C].
const SLOT_STRIDE: u64 = 48;
const CHUNK_BITS: u64 = 64;
const SLOT_BASE: u64 = 72;

/// The offset in an address space of its segment table
/// [OFW-4.93 lv1 a:0x2DA000].
const SEGMENT_TABLE: u64 = 392;

/// The offsets in a segment object of the owner partition
/// [OFW-4.93 lv1 a:0x2D98D0], the segment [OFW-4.93 lv1 a:0x2D9974], the
/// size [OFW-4.93 lv1 a:0x2D98E4], the page shift word
/// [OFW-4.93 lv1 a:0x2D98F4] and the page table's address
/// [OFW-4.93 lv1 a:0x2D9B1C].
const OWNER: u64 = 56;
const INDEX: u64 = 64;
const SIZE: u64 = 72;
const PAGE_SHIFT: u64 = 88;
const PAGE_TABLE: u64 = 408;

/// The segment table entry's valid bit [OFW-4.93 lv1 a:0x2D9FFC]
/// [OFW-4.93 lv1 a:0x2DA010].
const ENTRY_VALID: u64 = 1 << 63;

/// The kernel's call: 0x20000 bytes and pages of 4 KB
/// [OFW-4.93 lv2_kernel a:0x800000000011A108-0x800000000011A118]
/// [OFW-4.93 lv2_kernel a:0x800000000007D188-0x800000000007D1A4]
/// [OFW-4.93 lv2_kernel a:0x800000000007D13C-0x800000000007D148].
const KERNEL_SIZE: u64 = 0x2_0000;
const KERNEL_PAGE_SHIFT: u64 = 12;

/// The count of files in the capture.
const CAPTURE_FILES: usize = 10;

/// The words of every file of the capture, by address.
///
/// Both reads of each word must agree, and no address is in two files.
fn words() -> BTreeMap<u64, u64> {
    let dir = cellgov_micro_suite::required_peek_dir!(IO_SEGMENT_CAPTURE);
    let mut words = BTreeMap::new();
    let entries = std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let mut files = 0;
    for entry in entries {
        let path = entry.expect("a directory entry").path();
        let name = path.display().to_string();
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut lines = text.lines();
        let header = lines.next();
        assert!(
            header == Some("address\treads\tagree\tdoubleword")
                || header == Some("address\treads\tagree\tword"),
            "{name}: header {header:?}"
        );
        for line in lines {
            let row: Vec<&str> = line.split('\t').collect();
            assert_eq!(row.len(), 4, "{name}: {line}");
            assert_eq!(row[1..3], ["2", "yes"], "{name}: {line}");
            assert_eq!(
                words.insert(hex(row[0]), hex(row[3])),
                None,
                "{name}: {line}"
            );
        }
        files += 1;
    }
    assert_eq!(files, CAPTURE_FILES, "{}", dir.display());
    words
}

fn hex(cell: &str) -> u64 {
    let digits = cell
        .strip_prefix("0x")
        .unwrap_or_else(|| panic!("{cell} is not 0x hex"));
    u64::from_str_radix(digits, 16).unwrap_or_else(|e| panic!("{cell}: {e}"))
}

/// The captured word at `address`.
fn word(words: &BTreeMap<u64, u64>, address: u64) -> u64 {
    *words
        .get(&address)
        .unwrap_or_else(|| panic!("no captured word at {address:#x}"))
}

/// Address space 0, from the table's global.
fn space_0(words: &BTreeMap<u64, u64>) -> u64 {
    let table = word(words, word(words, TABLE_TOC_SLOT));
    word(words, table)
}

#[test]
fn each_4_93_worker_descriptor_is_the_captured_memory_call_entry_and_4_92_has_no_worker() {
    let path = cellgov_micro_suite::required_peek!(LIVE_TABLE_CAPTURE, "memory_call_table.tsv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}"));
    type Lookup = fn(&str) -> Option<&'static IoSegmentWorker>;
    let lookups: [(u64, Lookup); 3] = [
        (PUT_IOPTE, crate::lv1::device_bus::put_iopte_worker),
        (ALLOCATE_IO_SEGMENT, io_segment_worker),
        (RELEASE_IO_SEGMENT, io_segment_release_worker),
    ];
    for (number, lookup) in lookups {
        let worker = lookup("4.93").expect("the 4.93 worker");
        assert_eq!(
            table_entry("4.93", number),
            Some(TableEntry::Handler(MEMORY_CALL_THUNK)),
            "{number}"
        );
        let rows: Vec<Vec<&str>> = text
            .lines()
            .skip(1)
            .map(|line| line.split('\t').collect())
            .filter(|row: &Vec<&str>| row[0] == number.to_string())
            .collect();
        assert_eq!(rows.len(), 1, "rows for {number}");
        assert_eq!(hex(rows[0][1]), u64::from(worker.descriptor), "{number}");
        assert_eq!(lookup("4.92"), None, "{number}");
    }
}

/// The word at +16 of address space 0 holds the shift of its size. The
/// capture `lv1_device_dma_segments` read it at that address.
#[test]
fn the_size_shift_of_address_space_0_is_the_captured_word() {
    let space = space_0(&words());
    let path = cellgov_micro_suite::required_peek!(DMA_SEGMENTS_CAPTURE, "segment_words.tsv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}"));
    let rows: Vec<Vec<&str>> = text
        .lines()
        .skip(1)
        .map(|line| line.split('\t').collect())
        .filter(|row: &Vec<&str>| hex(row[0]) == space + SIZE_SHIFT)
        .collect();
    assert_eq!(rows.len(), 1, "rows for {:#x}", space + SIZE_SHIFT);
    assert_eq!(rows[0][1..3], ["2", "yes"]);
    assert_eq!(hex(rows[0][3]), u64::from(IO_ADDRESS_SPACE_SHIFT));
}

#[test]
fn the_reference_console_holds_one_io_address_space() {
    let words = words();
    let count = word(&words, word(&words, COUNT_TOC_SLOT));
    assert_eq!(count, IO_ADDRESS_SPACE_COUNT);
}

/// Each page of the kernel's segment holds the entry of the kernel's
/// `put_iopte` call: the flags [`KERNEL_IOPTE_FLAGS`] and
/// the I/O id [`PUT_IOPTE_FREE_IO_ID`]
/// [OFW-4.93 lv1 a:0x2D6478-0x2D6494].
#[test]
fn each_page_of_the_kernel_segment_holds_the_kernel_put_iopte_entry() {
    use crate::lv1::device_bus::{
        IOPTE_PP_MASK, KERNEL_IOPTE_FLAGS, PUT_IOPTE_FLAGS_MASK, PUT_IOPTE_FREE_IO_ID,
        PUT_IOPTE_IO_ID_MAX,
    };
    let words = words();
    let space = space_0(&words);
    let chunk = word(&words, word(&words, space + ALLOCATOR + CHUNKS));
    let segment = word(&words, word(&words, chunk + SLOT_BASE));
    let page_table = word(&words, segment + PAGE_TABLE);
    let pages = KERNEL_SIZE >> KERNEL_PAGE_SHIFT;
    assert_eq!(pages, 32);
    let entries: Vec<u64> = (0..pages)
        .map(|n| word(&words, page_table + 8 * n))
        .collect();
    assert_eq!(entries.len(), 32);
    for (n, entry) in (0u64..).zip(&entries) {
        assert_eq!(entry & PUT_IOPTE_FLAGS_MASK, KERNEL_IOPTE_FLAGS, "page {n}");
        assert_ne!(entry & IOPTE_PP_MASK, 0, "page {n}");
        assert_eq!(
            entry & PUT_IOPTE_IO_ID_MAX,
            PUT_IOPTE_FREE_IO_ID,
            "page {n}"
        );
    }
}

/// The kernel's segment is segment 0, so its bus address is 0, and the
/// partition holds no other segment up to [`IO_SEGMENT_INDEX_MAX`].
#[test]
fn the_kernel_call_holds_segment_0_and_segments_1_to_7_are_free() {
    let words = words();
    let space = space_0(&words);
    let chunk = word(&words, word(&words, space + ALLOCATOR + CHUNKS));
    let bits = word(&words, word(&words, chunk + CHUNK_BITS));
    let free: Vec<u64> = (0..=IO_SEGMENT_INDEX_MAX)
        .filter(|segment| bits & (1 << segment) != 0)
        .collect();
    assert_eq!(free, (1..=IO_SEGMENT_INDEX_MAX).collect::<Vec<_>>());

    let stride = word(&words, chunk + SLOT_STRIDE);
    assert_eq!(stride, 8);
    let segment = word(&words, word(&words, chunk + SLOT_BASE));
    assert_ne!(word(&words, segment + OWNER), 0, "a partition's segment");
    let index = word(&words, segment + INDEX);
    assert_eq!(index, 0);
    assert_eq!(io_segment_address(index), 0);
    assert_eq!(word(&words, segment + SIZE), KERNEL_SIZE);
    assert_eq!(word(&words, segment + PAGE_SHIFT), KERNEL_PAGE_SHIFT);
    assert!(IO_SEGMENT_PAGE_SHIFTS.contains(&KERNEL_PAGE_SHIFT));
    const { assert!(KERNEL_SIZE <= IO_SEGMENT_SIZE_MAX) };

    // Field 1 at [OFW-4.93 lv1 a:0x2D9FF8-0x2DA014] is the page shift's
    // code for pages of 4 KB; a page table of one 4 KB page adds 0 at bit 5.
    let table = word(&words, space + SEGMENT_TABLE);
    let page_table = word(&words, segment + PAGE_TABLE);
    let entries: Vec<u64> = (0..=IO_SEGMENT_INDEX_MAX)
        .map(|n| word(&words, table + 8 * n))
        .collect();
    let mut expected = vec![0; entries.len()];
    expected[0] = ENTRY_VALID | page_table | 1;
    assert_eq!(entries, expected);
}
