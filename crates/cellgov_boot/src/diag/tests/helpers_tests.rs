//! Region labelling and longest-readable-prefix probing over guest memory.

use super::*;
use cellgov_core::Runtime;
use cellgov_mem::{GuestMemory, PageSize, Region};
use cellgov_time::Budget;

fn rt_with_layout() -> Runtime {
    let mem = GuestMemory::from_regions(vec![
        Region::new(0, 0x4000_0000, "main", PageSize::Page64K),
        Region::new(0xD000_0000, 0x0001_0000, "stack", PageSize::Page4K),
    ])
    .unwrap();
    Runtime::new(mem, Budget::new(1), 100)
}

/// `(case, addr, len, label)` over [`rt_with_layout`].
const REGION_LABEL_CASES: &[(&str, u64, u64, &str)] = &[
    ("names the stack region", 0xD000_FFF0, 4, "stack"),
    ("names the main region", 0x0010_0000, 4, "main"),
    (
        "an unmapped address is not misattributed",
        0x8000_0000,
        4,
        "<unmapped>",
    ),
];

#[test]
fn region_label_at_names_the_region_each_address_falls_in() {
    let rt = rt_with_layout();
    assert_eq!(REGION_LABEL_CASES.len(), 3);
    for &(case, addr, len, want) in REGION_LABEL_CASES {
        assert_eq!(
            region_label_at(rt.memory(), addr, len),
            want,
            "{case}: region_label_at(0x{addr:x}, {len})"
        );
    }
}

/// `(case, buf, len, readable prefix length)` over [`rt_with_layout`];
/// main ends at 0x4000_0000 with nothing mapped after it.
const READABLE_PREFIX_CASES: &[(&str, u64, u64, Option<u64>)] = &[
    ("a zero length has no prefix", 0, 0, None),
    (
        "an entirely unmapped buffer has no prefix",
        0x8000_0000,
        64,
        None,
    ),
    ("nothing is readable at main's end", 0x4000_0000, 1, None),
    (
        "the prefix stops exactly at the region boundary",
        0x4000_0000 - 16,
        64,
        Some(16),
    ),
    (
        "a fully mapped buffer is readable in full",
        0x0010_0000,
        64,
        Some(64),
    ),
    (
        "a single byte before the boundary is a one-byte prefix",
        0x4000_0000 - 1,
        2,
        Some(1),
    ),
];

#[test]
fn longest_readable_prefix_stops_at_the_first_unmapped_byte() {
    let rt = rt_with_layout();
    assert_eq!(READABLE_PREFIX_CASES.len(), 6);
    for &(case, buf, len, want) in READABLE_PREFIX_CASES {
        let got = longest_readable_prefix(rt.memory(), buf, len);
        assert_eq!(
            got.as_ref().map(|(n, _)| *n),
            want,
            "{case}: longest_readable_prefix(0x{buf:x}, {len})"
        );
        if let Some((n, bytes)) = got {
            assert_eq!(
                bytes.len() as u64,
                n,
                "{case}: longest_readable_prefix(0x{buf:x}, {len}) bytes"
            );
        }
    }
}
