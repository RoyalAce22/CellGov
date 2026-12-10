//! Whether a byte range touches a caching-inhibited region.

use super::*;
use crate::{PageSize, Region};

const CACHED: u64 = 0x1000_0000;
const INHIBITED: u64 = 0x1001_0000;

/// A cacheable region and an inhibited region end to end with it.
fn memory() -> GuestMemory {
    GuestMemory::from_regions(vec![
        Region::new(CACHED, 0x1_0000, "cached", PageSize::Page64K),
        Region::new(INHIBITED, 0x1_0000, "inhibited", PageSize::Page64K).with_caching_inhibited(),
    ])
    .expect("disjoint regions")
}

#[test]
fn a_range_touches_inhibited_storage_only_when_one_of_its_bytes_is_inhibited() {
    let mem = memory();
    // (base, len, whether a byte is caching-inhibited). Sorted by base, then len.
    let cases: [(u64, u64, bool); 11] = [
        (CACHED, 0x1_0000, false),
        (CACHED, 0x1_0001, true),
        (INHIBITED - 0x80, 0x80, false),
        (INHIBITED - 0x6C, 0x80, true),
        (INHIBITED - 0x10, u64::MAX, true),
        (INHIBITED, 0x1, true),
        (INHIBITED + 0x14, 0, false),
        (INHIBITED + 0x14, 0x80, true),
        (INHIBITED + 0xFF80, 0x80, true),
        (INHIBITED + 0x1_0000, 0x80, false),
        (u64::MAX - 0x7F, 0x100, false),
    ];
    for (base, len, want) in cases {
        assert_eq!(
            mem.touches_caching_inhibited(base, len),
            want,
            "range 0x{base:x}+0x{len:x}"
        );
    }
}
