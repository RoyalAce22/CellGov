//! The read-only spans: which writes a protected memory refuses, and the
//! views it gives a unit.

use super::*;
use crate::{ByteRange, GuestAddr, PageSize, Region, RegionAccess};

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).unwrap()
}

fn memory() -> GuestMemory {
    GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)]).unwrap()
}

#[test]
fn declared_read_only_spans_that_overlap_or_touch_merge() {
    let mut mem = memory();
    mem.declare_read_only(0x2000, 0x100);
    mem.declare_read_only(0x1000, 0x100);
    mem.declare_read_only(0x1100, 0x10);
    mem.declare_read_only(0x3000, 0);
    assert_eq!(mem.read_only_spans(), [(0x1000, 0x1110), (0x2000, 0x2100)]);
}

#[test]
fn a_protected_memory_refuses_each_write_that_reaches_a_read_only_span() {
    let mut mem = memory();
    mem.declare_read_only(0x1000, 0x100);
    assert_eq!(
        mem.apply_commit(range(0x1000, 4), &[1; 4]),
        Ok(()),
        "the loader writes before the protection"
    );
    mem.protect_read_only();
    // (start, length, first refused byte). Sorted by start.
    for (start, len, refused) in [
        (0xFFC, 4, None),
        (0xFFC, 8, Some(0x1000)),
        (0x1000, 4, Some(0x1000)),
        (0x10FC, 8, Some(0x10FC)),
        (0x1100, 4, None),
    ] {
        let expected = refused.map(|addr| MemError::ReservedWrite {
            addr,
            region: READ_ONLY,
        });
        assert_eq!(
            mem.validate_write(range(start, len), len as usize).err(),
            expected,
            "a write of {len} at 0x{start:x}"
        );
        assert_eq!(
            mem.apply_commit(range(start, len), &vec![2; len as usize])
                .err(),
            expected,
            "a commit of {len} at 0x{start:x}"
        );
    }
    assert_eq!(
        mem.read(range(0x1000, 4)).as_deref(),
        Some(&[1u8; 4][..]),
        "the span keeps its bytes"
    );
}

#[test]
fn a_protected_memory_gives_each_read_only_span_its_own_view_that_refuses_writes() {
    // Four regions: a span that ends where its region ends (the next
    // region starts at the span's end), a span that starts where its
    // region starts (the region before ends at its start), and a span in
    // a region that already refuses writes.
    let mut mem = GuestMemory::from_regions(vec![
        Region::new(0, 0x2000, "low", PageSize::Page4K),
        Region::new(0x2000, 0x2000, "mid", PageSize::Page4K),
        Region::new(0x4000, 0x2000, "high", PageSize::Page4K),
        Region::with_access(
            0x6000,
            0x1000,
            "reserved",
            PageSize::Page4K,
            RegionAccess::ReservedZeroReadable,
        ),
    ])
    .unwrap();
    mem.declare_read_only(0x1000, 0x1000);
    mem.declare_read_only(0x4000, 0x1000);
    mem.declare_read_only(0x6000, 0x800);
    // A view count past the expected seven ends the collection, so a
    // splitter that stops ending fails the comparison and runs no further.
    let views = |mem: &GuestMemory| -> Vec<(u64, usize, Option<&'static str>)> {
        mem.region_views()
            .take(12)
            .map(|v| (v.base, v.bytes.len(), v.write_refused_by))
            .collect()
    };
    assert_eq!(
        views(&mem),
        [
            (0, 0x2000, None),
            (0x2000, 0x2000, None),
            (0x4000, 0x2000, None),
            (0x6000, 0x1000, Some("reserved"))
        ],
        "unprotected"
    );
    mem.protect_read_only();
    assert_eq!(
        views(&mem),
        [
            (0, 0x1000, None),
            (0x1000, 0x1000, Some(READ_ONLY)),
            (0x2000, 0x2000, None),
            (0x4000, 0x1000, Some(READ_ONLY)),
            (0x5000, 0x1000, None),
            (0x6000, 0x800, Some("reserved")),
            (0x6800, 0x800, Some("reserved"))
        ]
    );
}
