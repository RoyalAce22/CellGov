//! The blocks and entries of the allocators of devices 0, 1 and 2 of bus
//! 1, held to the console captures of them after boot.

use std::collections::BTreeMap;

use super::*;

/// The global that holds the system bus object, from the TOC slot
/// r2 - 27872 [OFW-4.93 lv1 a:0x353358-0x35335C].
const SYSTEM_BUS_GLOBAL: u64 = 0x36_82C0;

/// The base of the backend's pool slots [OFW-4.93 lv1 a:0x22D3B0-0x22D3F0],
/// and the pool index of devices 0, 1 and 2
/// [OFW-4.93 lv1 a:0x22B838-0x22B844] [OFW-4.93 lv1 a:0x3A9AC4].
const POOL_SLOTS: u64 = 32;
const POOL_INDEXES: [u64; 3] = [0, 3, 4];

/// The offsets in a pool of its allocator index k
/// [OFW-4.93 lv1 a:0x22CA84], and of the two words that the address step
/// subtracts [OFW-4.93 lv1 a:0x22D584-0x22D598]
/// [OFW-4.93 lv1 a:0x22D6B8-0x22D6CC].
const POOL_KIND: u64 = 160;
const POOL_BASE_WORDS: [u64; 2] = [168, 176];

/// The base of the backend's allocator table for the partition's calls
/// [OFW-4.93 lv1 a:0x22CCA8].
const PARTITION_ALLOCATORS: u64 = 328;

/// The offsets in an allocator of its first range
/// [OFW-4.93 lv1 a:0x22A1FC-0x22A210], its block list head
/// [OFW-4.93 lv1 a:0x22AD1C] and the word that scales a new block
/// [OFW-4.93 lv1 a:0x22A490].
const FIRST_RANGE: [u64; 2] = [8, 16];
const BLOCK_HEAD: u64 = 24;
const BLOCK_SCALE: u64 = 48;

/// The offsets in a block of its key and next block
/// [OFW-4.93 lv1 a:0x22AD30-0x22AD3C], its start, size and page shift
/// [OFW-4.93 lv1 a:0x22B128-0x22B154], its entry list
/// [OFW-4.93 lv1 a:0x22AD54] and its page size [OFW-4.93 lv1 a:0x22B188].
const BLOCK_KEY: u64 = 8;
const BLOCK_NEXT: u64 = 32;
const BLOCK_START: u64 = 40;
const BLOCK_SIZE: u64 = 48;
const BLOCK_SHIFT: u64 = 56;
const BLOCK_ENTRIES: u64 = 64;
const BLOCK_PAGE: u64 = 88;

/// The offsets in an entry of its key, its two offset words, its next
/// entry, its size and its block [OFW-4.93 lv1 a:0x22AEE8-0x22AF04]
/// [OFW-4.93 lv1 a:0x22ADC4].
const ENTRY_KEY: u64 = 8;
const ENTRY_OFFSETS: [u64; 2] = [16, 40];
const ENTRY_NEXT: u64 = 32;
const ENTRY_SIZE: u64 = 48;
const ENTRY_BLOCK: u64 = 56;

/// A bound on the length of each walked list.
const LIST_MAX: usize = 16;

/// The words of each file of the capture `capture`, added to `words`.
///
/// Both reads of each word must agree, and a word that two files hold
/// must hold one value. Returns the count of files.
fn read_capture(capture: &str, words: &mut BTreeMap<u64, u64>) -> usize {
    let dir = cellgov_micro_suite::required_peek_dir!(capture);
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
        let hex = |cell: &str| {
            let digits = cell
                .strip_prefix("0x")
                .unwrap_or_else(|| panic!("{name}: {cell} is not 0x hex"));
            u64::from_str_radix(digits, 16).unwrap_or_else(|e| panic!("{name}: {cell}: {e}"))
        };
        for line in lines {
            let row: Vec<&str> = line.split('\t').collect();
            assert_eq!(row.len(), 4, "{name}: {line}");
            assert_eq!(row[1..3], ["2", "yes"], "{name}: {line}");
            let value = hex(row[3]);
            if let Some(earlier) = words.insert(hex(row[0]), value) {
                assert_eq!(earlier, value, "{name}: {line}");
            }
        }
        files += 1;
    }
    files
}

/// The words of the entries capture and the segments capture.
fn words() -> BTreeMap<u64, u64> {
    let mut words = BTreeMap::new();
    assert_eq!(read_capture(DMA_ENTRIES_CAPTURE, &mut words), 5);
    assert_eq!(read_capture(DMA_SEGMENTS_CAPTURE, &mut words), 13);
    words
}

fn word(words: &BTreeMap<u64, u64>, address: u64) -> u64 {
    *words
        .get(&address)
        .unwrap_or_else(|| panic!("no captured word at {address:#x}"))
}

/// The pool and the partition allocator of `allocator`'s device.
fn pool_and_allocator(words: &BTreeMap<u64, u64>, allocator: &DmaAllocator) -> (u64, u64) {
    let bus = word(words, SYSTEM_BUS_GLOBAL);
    let index = POOL_INDEXES[usize::try_from(allocator.device).expect("a device index")];
    let pool = word(words, bus + POOL_SLOTS + 8 * index);
    let kind = word(words, pool + POOL_KIND);
    (pool, word(words, bus + PARTITION_ALLOCATORS + 8 * kind))
}

/// The items of the list that starts at `head` and links through
/// `next`, in list order.
fn list(words: &BTreeMap<u64, u64>, head: u64, next: u64) -> Vec<u64> {
    let mut items = Vec::new();
    let mut item = head;
    for _ in 0..LIST_MAX {
        if item == 0 {
            break;
        }
        items.push(item);
        item = word(words, item + next);
    }
    assert_eq!(item, 0, "the list at {head:#x} ends");
    items
}

/// The offset and size of each entry of `block`, in list order, after a
/// check of each entry's key, offset words and block.
fn entries(words: &BTreeMap<u64, u64>, block: u64) -> Vec<(u64, u64)> {
    let head = word(words, block + BLOCK_ENTRIES);
    list(words, head, ENTRY_NEXT)
        .into_iter()
        .map(|entry| {
            assert_eq!(
                word(words, entry + ENTRY_KEY),
                word(words, block + BLOCK_KEY)
            );
            assert_eq!(word(words, entry + ENTRY_BLOCK), block);
            let [first, second] = ENTRY_OFFSETS.map(|offset| word(words, entry + offset));
            assert_eq!(first, second, "entry {entry:#x}");
            (first, word(words, entry + ENTRY_SIZE))
        })
        .collect()
}

#[test]
fn each_allocator_row_holds_its_captured_range_pool_base_and_block_scale() {
    let words = words();
    assert_eq!(DMA_ALLOCATORS.len(), 3);
    for allocator in DMA_ALLOCATORS {
        let (pool, object) = pool_and_allocator(&words, allocator);
        let pool_base: u64 = POOL_BASE_WORDS
            .iter()
            .map(|offset| word(&words, pool + offset))
            .sum();
        let [base, size] = FIRST_RANGE.map(|offset| word(&words, object + offset));
        // The cap on the end is above the end of each captured range.
        assert_eq!(
            allocator.segments(),
            (base >> DMA_SEGMENT_SHIFT)..((base + size) >> DMA_SEGMENT_SHIFT),
            "device {}",
            allocator.device
        );
        assert_eq!(
            (base, size, pool_base, word(&words, object + BLOCK_SCALE)),
            (
                allocator.range_base,
                allocator.range_size,
                allocator.pool_base,
                allocator.block_scale
            ),
            "device {}",
            allocator.device
        );
    }
}

/// The first call of each device met an empty allocator, whose new block
/// takes the first segment of the range.
#[test]
fn each_devices_first_captured_region_is_at_the_first_segment_of_its_range() {
    let firsts: Vec<u64> = DMA_ALLOCATORS
        .iter()
        .map(|allocator| {
            let first = game_os_dma_regions("4.93", 1, allocator.device)
                .next()
                .expect("a captured region");
            assert_eq!(
                first.address,
                allocator.bus_address(allocator.segments().start << DMA_SEGMENT_SHIFT),
                "device {}",
                allocator.device
            );
            first.address
        })
        .collect();
    assert_eq!(firsts, [0xC000_0000; 3]);
}

/// Each block's entries are the captured regions in the block, in offset
/// order, so lv1 holds no entry of its own in the partition's blocks.
/// Each block's page shift is the page shift of its regions' rows.
#[test]
fn each_captured_block_holds_the_captured_regions_in_offset_order_at_their_page_shift() {
    let words = words();
    let mut counts = Vec::new();
    for allocator in DMA_ALLOCATORS {
        let (_, object) = pool_and_allocator(&words, allocator);
        let mut found = Vec::new();
        for block in list(&words, word(&words, object + BLOCK_HEAD), BLOCK_NEXT) {
            let start = word(&words, block + BLOCK_START);
            let shift = word(&words, block + BLOCK_SHIFT);
            let entries = entries(&words, block);
            assert!(
                entries.windows(2).all(|pair| pair[0].0 < pair[1].0),
                "{entries:x?}"
            );
            found.extend(
                entries
                    .iter()
                    .map(|&(offset, size)| (start + offset, size, shift)),
            );
        }
        found.sort_unstable();
        let mut expected: Vec<(u64, u64, u64)> = game_os_dma_regions("4.93", 1, allocator.device)
            .map(|row| {
                (
                    allocator.found_address(row.address),
                    dma_region_rounded_size(row.size),
                    row.page_shift,
                )
            })
            .collect();
        expected.sort_unstable();
        assert_eq!(found, expected, "device {}", allocator.device);
        counts.push(found.len());
    }
    assert_eq!(counts, [1, 5, 5]);
}

/// The search places a block's first region at its start, so the head
/// entry of each captured block is the region that made it.
#[test]
fn each_captured_block_has_the_size_and_page_that_its_head_region_gives() {
    let words = words();
    let mut blocks = 0;
    for allocator in DMA_ALLOCATORS {
        let (_, object) = pool_and_allocator(&words, allocator);
        for block in list(&words, word(&words, object + BLOCK_HEAD), BLOCK_NEXT) {
            let shift = word(&words, block + BLOCK_SHIFT);
            let (offset, size) = entries(&words, block)[0];
            assert_eq!(offset, 0, "block {block:#x}");
            assert_eq!(
                Some(word(&words, block + BLOCK_SIZE)),
                dma_block_size(size, shift, allocator.block_scale),
                "block {block:#x}"
            );
            assert_eq!(
                word(&words, block + BLOCK_PAGE),
                dma_page_size(shift),
                "block {block:#x}"
            );
            let start = word(&words, block + BLOCK_START);
            assert_eq!(start % DMA_BLOCK_SIZE_MAX, 0, "block {block:#x}");
            assert!(
                allocator.segments().contains(&(start >> DMA_SEGMENT_SHIFT)),
                "block {block:#x}"
            );
            blocks += 1;
        }
    }
    assert_eq!(blocks, 7);
}
