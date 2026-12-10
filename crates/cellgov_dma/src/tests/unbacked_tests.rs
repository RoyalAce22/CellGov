//! The first byte of a range that no region holds.

use cellgov_mem::{GuestMemory, PageSize, Region};

use super::first_unbacked;

/// Two regions that touch at `TOUCH`, and a third behind a gap.
const FIRST: u64 = 0x1000;
const TOUCH: u64 = 0x2000;
const SECOND_END: u64 = 0x3000;
const GAP_END: u64 = 0x4000;
const THIRD_END: u64 = 0x5000;

fn memory() -> GuestMemory {
    GuestMemory::from_regions(vec![
        Region::new(FIRST, 0x1000, "first", PageSize::Page4K),
        Region::new(TOUCH, 0x1000, "second", PageSize::Page4K),
        Region::new(GAP_END, 0x1000, "third", PageSize::Page4K),
    ])
    .expect("disjoint regions")
}

#[test]
fn the_first_byte_no_region_holds_is_found_across_regions_that_touch_and_past_a_gap() {
    // (the range's address, its length, the first byte no region holds).
    // Sorted by address.
    let rows = [
        (0, 0x100, Some(0)),
        (FIRST, 0x1000, None),
        (FIRST, 0x2000, None),
        (FIRST, 0x2001, Some(SECOND_END)),
        (TOUCH - 8, 16, None),
        (SECOND_END - 8, 16, Some(SECOND_END)),
        (SECOND_END + 0x100, 0x10, Some(SECOND_END + 0x100)),
        (GAP_END, 0x1001, Some(THIRD_END)),
        (u64::MAX - 7, 16, Some(u64::MAX - 7)),
    ];
    let memory = memory();
    for (ea, len, expected) in rows {
        assert_eq!(
            first_unbacked(&memory, ea, len),
            expected,
            "{len:#x} bytes at {ea:#x}"
        );
    }
}
