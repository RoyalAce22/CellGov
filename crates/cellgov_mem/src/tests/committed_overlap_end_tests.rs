//! The end of the committed regions a window overlaps.

use super::*;
use crate::{PageSize, Region};

/// Two regions with a gap between them: `[0x1000, 0x2000)` and
/// `[0x4000, 0x5000)`.
fn memory() -> GuestMemory {
    GuestMemory::from_regions(vec![
        Region::new(0x1000, 0x1000, "low", PageSize::Page4K),
        Region::new(0x4000, 0x1000, "high", PageSize::Page4K),
    ])
    .expect("disjoint regions")
}

#[test]
fn each_window_answers_the_end_of_the_highest_region_it_overlaps() {
    let mem = memory();
    let cases: [(u64, u64, Option<u64>); 9] = [
        (0x1800, 0, None),
        (u64::MAX - 1, 4, Some(u64::MAX)),
        (u64::MAX - 0x10, 0x10, None),
        (0x2000, 0x2000, None),
        (0x0, 0x1000, None),
        (0x1FFF, 1, Some(0x2000)),
        (0x0, 0x1001, Some(0x2000)),
        (0x1800, 0x2801, Some(0x5000)),
        (0x4FFF, 0x10, Some(0x5000)),
    ];
    for (addr, size, expected) in cases {
        assert_eq!(
            mem.committed_overlap_end(addr, size),
            expected,
            "window 0x{addr:x}+0x{size:x}"
        );
    }
}
