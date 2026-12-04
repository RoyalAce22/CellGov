//! GuestMemory COW independence, region access policy, content hashing, and pool reuse.

use super::*;
use crate::addr::GuestAddr;

fn range(start: u64, length: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(start), length).unwrap()
}

#[test]
fn new_is_zero_initialized() {
    let mem = GuestMemory::new(16);
    assert_eq!(mem.size(), 16);
    let bytes = mem.read(range(0, 16)).unwrap();
    assert_eq!(*bytes, [0u8; 16]);
}

const COW_OFFSET: u64 = 0;
const COW_LEN: u64 = 4;
const ORIGINAL_BYTES: [u8; 4] = [0x11, 0x22, 0x33, 0x44];
const FORKED_BYTES: [u8; 4] = [0xAA, 0xBB, 0xCC, 0xDD];

fn make_seeded_cow_pair() -> (GuestMemory, GuestMemory) {
    let mut original = GuestMemory::new(16);
    original
        .apply_commit(range(COW_OFFSET, COW_LEN), &ORIGINAL_BYTES)
        .unwrap();
    let clone = original.clone();
    debug_assert_eq!(
        original.read(range(COW_OFFSET, COW_LEN)).unwrap(),
        clone.read(range(COW_OFFSET, COW_LEN)).unwrap(),
    );
    (original, clone)
}

#[test]
fn write_to_original_does_not_leak_into_clone() {
    let (mut original, clone) = make_seeded_cow_pair();
    original
        .apply_commit(range(COW_OFFSET, COW_LEN), &FORKED_BYTES)
        .unwrap();

    assert_eq!(
        original
            .read(range(COW_OFFSET, COW_LEN))
            .as_deref()
            .unwrap(),
        &FORKED_BYTES
    );
    assert_eq!(
        clone.read(range(COW_OFFSET, COW_LEN)).as_deref().unwrap(),
        &ORIGINAL_BYTES,
        "COW fork failed: write to original leaked into clone",
    );
}

#[test]
fn write_to_clone_does_not_leak_into_original() {
    let (original, mut clone) = make_seeded_cow_pair();
    clone
        .apply_commit(range(COW_OFFSET, COW_LEN), &FORKED_BYTES)
        .unwrap();

    assert_eq!(
        original
            .read(range(COW_OFFSET, COW_LEN))
            .as_deref()
            .unwrap(),
        &ORIGINAL_BYTES,
        "COW fork failed: write to clone leaked into original",
    );
    assert_eq!(
        clone.read(range(COW_OFFSET, COW_LEN)).as_deref().unwrap(),
        &FORKED_BYTES
    );
}

#[test]
fn clone_hash_remains_valid_after_original_writes() {
    let (mut original, clone) = make_seeded_cow_pair();
    let clone_hash_before = clone.content_hash();
    original
        .apply_commit(range(COW_OFFSET, COW_LEN), &FORKED_BYTES)
        .unwrap();

    assert_ne!(
        original.content_hash(),
        clone_hash_before,
        "original's content_hash failed to reflect post-write bytes",
    );
    assert_eq!(
        clone.content_hash(),
        clone_hash_before,
        "clone's content_hash drifted after original's write",
    );
}

#[test]
fn original_hash_remains_valid_after_clone_writes() {
    let (original, mut clone) = make_seeded_cow_pair();
    let original_hash_before = original.content_hash();
    clone
        .apply_commit(range(COW_OFFSET, COW_LEN), &FORKED_BYTES)
        .unwrap();

    assert_ne!(
        clone.content_hash(),
        original_hash_before,
        "clone's content_hash failed to reflect post-write bytes",
    );
    assert_eq!(
        original.content_hash(),
        original_hash_before,
        "original's content_hash drifted after clone's write",
    );
}

#[test]
fn read_in_range() {
    let mut mem = GuestMemory::new(16);
    mem.apply_commit(range(4, 4), &[1, 2, 3, 4]).unwrap();
    assert_eq!(mem.read(range(4, 4)).as_deref().unwrap(), &[1, 2, 3, 4]);
}

#[test]
fn zero_length_reads_at_boundaries() {
    let mem = GuestMemory::new(16);
    let cases: &[(&str, u64)] = &[("in-bounds start", 8), ("size boundary", 16)];
    assert_eq!(cases.len(), 2);
    for &(name, addr) in cases {
        let bytes = mem.read(range(addr, 0));
        assert!(
            bytes.as_deref().is_some_and(<[u8]>::is_empty),
            "{name}: read(range({addr:#x}, 0)) on 16 bytes gave {bytes:?}"
        );
    }
}

#[test]
fn reads_past_the_end_are_none() {
    let mem = GuestMemory::new(16);
    let cases: &[(&str, u64, u64)] = &[("overruns the end", 15, 2), ("starts past the end", 17, 1)];
    assert_eq!(cases.len(), 2);
    for &(name, addr, len) in cases {
        assert_eq!(
            mem.read(range(addr, len)),
            None,
            "{name}: read(range({addr:#x}, {len})) on 16 bytes"
        );
    }
}

#[test]
fn commit_writes_visible_on_read() {
    let mut mem = GuestMemory::new(8);
    mem.apply_commit(range(0, 4), &[0xde, 0xad, 0xbe, 0xef])
        .unwrap();
    assert_eq!(
        mem.read(range(0, 4)).as_deref().unwrap(),
        &[0xde, 0xad, 0xbe, 0xef]
    );
    assert_eq!(mem.read(range(4, 4)).as_deref().unwrap(), &[0, 0, 0, 0]);
}

#[test]
fn commit_length_mismatch_rejected() {
    let mut mem = GuestMemory::new(16);
    let err = mem.apply_commit(range(0, 4), &[1, 2, 3]).unwrap_err();
    assert_eq!(err, MemError::LengthMismatch);
    assert_eq!(mem.read(range(0, 4)).as_deref().unwrap(), &[0, 0, 0, 0]);
}

#[test]
fn commit_out_of_range_rejected() {
    let mut mem = GuestMemory::new(8);
    let err = mem.apply_commit(range(6, 4), &[1, 2, 3, 4]).unwrap_err();
    assert!(matches!(err, MemError::Unmapped(_)));
    assert_eq!(mem.read(range(0, 8)).as_deref().unwrap(), &[0; 8]);
}

#[test]
fn read_checked_reports_unmapped_with_nearest_regions() {
    let mem = GuestMemory::from_regions(vec![
        Region::new(0, 0x100, "user_heap", PageSize::Page64K),
        Region::new(0x200, 0x100, "rsx", PageSize::Page64K),
    ])
    .unwrap();
    let err = mem.read_checked(range(0x150, 4)).unwrap_err();
    match err {
        MemError::Unmapped(ctx) => {
            assert_eq!(ctx.addr, 0x150);
            assert_eq!(ctx.nearest_below, Some("user_heap"));
            assert_eq!(ctx.nearest_above, Some("rsx"));
        }
        other => panic!("expected Unmapped, got {:?}", other),
    }
}

#[test]
fn a_range_overrunning_its_region_end_faults_with_a_mapped_start_address() {
    let mem = GuestMemory::from_regions(vec![
        Region::new(0, 0x100, "user_heap", PageSize::Page64K),
        Region::new(0x200, 0x100, "rsx", PageSize::Page64K),
    ])
    .unwrap();
    // 0xFC is inside user_heap; the last four bytes are not.
    let err = mem.read_checked(range(0xFC, 8)).unwrap_err();
    match err {
        MemError::Unmapped(ctx) => {
            assert_eq!(ctx.addr, 0xFC);
            assert!(
                mem.containing_region(ctx.addr, 1).is_some(),
                "the reported fault address is itself mapped",
            );
            assert_eq!(ctx.nearest_below, Some("user_heap"));
            assert_eq!(ctx.nearest_above, Some("rsx"));
        }
        other => panic!("expected Unmapped, got {:?}", other),
    }
}

#[test]
fn a_range_ending_exactly_on_a_region_end_is_readable() {
    let mem =
        GuestMemory::from_regions(vec![Region::new(0, 0x100, "user_heap", PageSize::Page64K)])
            .unwrap();
    assert_eq!(mem.read_checked(range(0xFC, 4)).unwrap().len(), 4);
    assert!(mem.read_checked(range(0xFC, 5)).is_err());
}

#[test]
fn fault_context_outside_all_regions_is_none() {
    // (name, heap region base, expected nearest_below, expected nearest_above)
    let cases: &[(&str, u64, Option<&str>, Option<&str>)] = &[
        ("no region below", 0x1000, None, Some("heap")),
        ("no region above", 0, Some("heap"), None),
    ];
    assert_eq!(cases.len(), 2);
    for &(name, base, below, above) in cases {
        let mem =
            GuestMemory::from_regions(vec![Region::new(base, 0x100, "heap", PageSize::Page64K)])
                .unwrap();
        let ctx = mem.fault_context(0x500);
        let ctx_fields = (ctx.addr, ctx.nearest_below, ctx.nearest_above);
        assert_eq!(
            ctx_fields,
            (0x500, below, above),
            "{name}: fault_context(0x500) with heap at {base:#x}"
        );
    }
}

#[test]
fn containing_region_finds_matching_region() {
    let mem = GuestMemory::from_regions(vec![
        Region::new(0, 0x100, "a", PageSize::Page64K),
        Region::new(0x200, 0x100, "b", PageSize::Page64K),
    ])
    .unwrap();
    assert_eq!(mem.containing_region(0x50, 16).unwrap().label(), "a");
    assert_eq!(mem.containing_region(0x250, 16).unwrap().label(), "b");
    assert!(mem.containing_region(0x150, 16).is_none());
    assert!(mem.containing_region(0xF0, 0x20).is_none());
}

#[test]
fn commit_zero_length_is_noop() {
    let mut mem = GuestMemory::new(8);
    mem.apply_commit(range(4, 0), &[]).unwrap();
    assert_eq!(mem.read(range(0, 8)).as_deref().unwrap(), &[0; 8]);
}

#[test]
fn overlapping_commits_apply_in_call_order() {
    let mut mem = GuestMemory::new(8);
    mem.apply_commit(range(0, 4), &[1, 1, 1, 1]).unwrap();
    mem.apply_commit(range(2, 4), &[2, 2, 2, 2]).unwrap();
    assert_eq!(
        mem.read(range(0, 8)).as_deref().unwrap(),
        &[1, 1, 2, 2, 2, 2, 0, 0]
    );
}

#[test]
fn content_hash_of_zero_initialized_is_stable() {
    let a = GuestMemory::new(16);
    let b = GuestMemory::new(16);
    assert_eq!(a.content_hash(), b.content_hash());
}

#[test]
fn content_hash_changes_on_commit() {
    let mut mem = GuestMemory::new(8);
    let before = mem.content_hash();
    mem.apply_commit(range(0, 4), &[1, 2, 3, 4]).unwrap();
    let after = mem.content_hash();
    assert_ne!(before, after);
}

#[test]
fn content_hash_is_size_sensitive() {
    let a = GuestMemory::new(8);
    let b = GuestMemory::new(16);
    assert_ne!(a.content_hash(), b.content_hash());
}

#[test]
fn content_hash_is_position_sensitive() {
    let mut a = GuestMemory::new(8);
    let mut b = GuestMemory::new(8);
    a.apply_commit(range(0, 1), &[0xff]).unwrap();
    b.apply_commit(range(4, 1), &[0xff]).unwrap();
    assert_ne!(a.content_hash(), b.content_hash());
}

#[test]
fn content_hash_round_trips_after_revert() {
    let mut mem = GuestMemory::new(4);
    let h0 = mem.content_hash();
    mem.apply_commit(range(0, 4), &[1, 2, 3, 4]).unwrap();
    assert_ne!(mem.content_hash(), h0);
    mem.apply_commit(range(0, 4), &[0, 0, 0, 0]).unwrap();
    assert_eq!(mem.content_hash(), h0);
}

#[test]
fn clone_is_independent() {
    let mut a = GuestMemory::new(4);
    a.apply_commit(range(0, 4), &[9, 9, 9, 9]).unwrap();
    let b = a.clone();
    a.apply_commit(range(0, 4), &[0, 0, 0, 0]).unwrap();
    assert_eq!(a.read(range(0, 4)).as_deref().unwrap(), &[0, 0, 0, 0]);
    assert_eq!(b.read(range(0, 4)).as_deref().unwrap(), &[9, 9, 9, 9]);
}

#[test]
fn new_constructs_single_region_at_base_zero() {
    let mem = GuestMemory::new(16);
    let regions: Vec<_> = mem.regions().collect();
    assert_eq!(regions.len(), 1);
    assert_eq!(regions[0].base(), 0);
    assert_eq!(regions[0].size(), 16);
    assert_eq!(regions[0].label(), "flat");
}

#[test]
fn from_regions_empty_produces_unmapped_memory() {
    let mem = GuestMemory::from_regions(vec![]).unwrap();
    assert_eq!(mem.size(), 0);
    assert_eq!(mem.read(range(0, 1)), None);
}

#[test]
fn from_regions_single_region_matches_new() {
    let a = GuestMemory::new(32);
    let b = GuestMemory::from_regions(vec![Region::new(0, 32, "flat", PageSize::Page64K)]).unwrap();
    assert_eq!(a.size(), b.size());
    assert_eq!(a.content_hash(), b.content_hash());
}

/// One two-region layout: (name, [(base, length); 2], expected region count or error).
type RegionLayoutCase = (&'static str, [(u64, usize); 2], Result<usize, MemError>);

#[test]
fn from_regions_accepts_or_rejects_each_layout() {
    let cases: &[RegionLayoutCase] = &[
        (
            "overlap at base",
            [(0, 0x100), (0, 0x100)],
            Err(MemError::OverlappingRegions),
        ),
        (
            "partial overlap",
            [(0, 0x100), (0x80, 0x100)],
            Err(MemError::OverlappingRegions),
        ),
        (
            "containment",
            [(0, 0x200), (0x80, 0x100)],
            Err(MemError::OverlappingRegions),
        ),
        ("adjacent", [(0, 0x100), (0x100, 0x100)], Ok(2)),
    ];
    assert_eq!(cases.len(), 4);
    for &(name, [(base_a, len_a), (base_b, len_b)], expected) in cases {
        let got = GuestMemory::from_regions(vec![
            Region::new(base_a, len_a, "a", PageSize::Page64K),
            Region::new(base_b, len_b, "b", PageSize::Page64K),
        ])
        .map(|mem| mem.regions().count());
        assert_eq!(
            got, expected,
            "{name}: regions [{base_a:#x}, +{len_a:#x}) and [{base_b:#x}, +{len_b:#x})"
        );
    }
}

#[test]
fn reserved_zero_readable_region_reads_zero_and_bumps_counter() {
    let mem = GuestMemory::from_regions(vec![Region::with_access(
        0xC000_0000,
        0x100,
        "rsx",
        PageSize::Page64K,
        RegionAccess::ReservedZeroReadable,
    )])
    .unwrap();
    assert_eq!(mem.provisional_read_count(), 0);
    let bytes = mem.read(range(0xC000_0000, 8)).unwrap();
    assert_eq!(*bytes, [0u8; 8]);
    assert_eq!(mem.provisional_read_count(), 1);
    let _ = mem.read(range(0xC000_0040, 4)).unwrap();
    assert_eq!(mem.provisional_read_count(), 2);
}

#[test]
fn reserved_region_writes_fault() {
    let cases: &[(u64, &'static str, RegionAccess)] = &[
        (0xC000_0000, "rsx", RegionAccess::ReservedZeroReadable),
        (0xE000_0000, "spu_reserved", RegionAccess::ReservedStrict),
    ];
    assert_eq!(cases.len(), 2);
    for &(base, name, access) in cases {
        let mut mem = GuestMemory::from_regions(vec![Region::with_access(
            base,
            0x100,
            name,
            PageSize::Page64K,
            access,
        )])
        .unwrap();
        let err = mem.apply_commit(range(base, 4), &[1, 2, 3, 4]).unwrap_err();
        assert_eq!(
            err,
            MemError::ReservedWrite {
                addr: base,
                region: name
            },
            "{name} ({access:?}) at {base:#x}: apply_commit"
        );
    }
}

#[test]
fn reserved_strict_region_blocks_reads_without_bumping_the_counter() {
    let mut mem = GuestMemory::from_regions(vec![Region::with_access(
        0xE000_0000,
        0x100,
        "spu_reserved",
        PageSize::Page64K,
        RegionAccess::ReservedStrict,
    )])
    .unwrap();
    assert_eq!(mem.read(range(0xE000_0000, 4)), None);
    assert_eq!(
        mem.apply_commit(range(0xE000_0000, 4), &[1, 2, 3, 4]),
        Err(MemError::ReservedWrite {
            addr: 0xE000_0000,
            region: "spu_reserved"
        })
    );
    assert_eq!(mem.provisional_read_count(), 0);
}

#[test]
fn read_write_region_does_not_bump_provisional_counter() {
    let mem = GuestMemory::new(0x100);
    let _ = mem.read(range(0, 16));
    assert_eq!(mem.provisional_read_count(), 0);
}

#[test]
fn multi_region_read_and_commit_route_by_address() {
    let mut mem = GuestMemory::from_regions(vec![
        Region::new(0, 0x100, "low", PageSize::Page64K),
        Region::new(0x1000, 0x100, "high", PageSize::Page64K),
    ])
    .unwrap();
    mem.apply_commit(range(0x10, 4), &[1, 2, 3, 4]).unwrap();
    mem.apply_commit(range(0x1010, 4), &[9, 9, 9, 9]).unwrap();
    assert_eq!(mem.read(range(0x10, 4)).as_deref().unwrap(), &[1, 2, 3, 4]);
    assert_eq!(
        mem.read(range(0x1010, 4)).as_deref().unwrap(),
        &[9, 9, 9, 9]
    );
    assert_eq!(mem.read(range(0x500, 4)), None);
}

#[test]
fn read_checked_reports_strict_reserved_read() {
    let mem = GuestMemory::from_regions(vec![Region::with_access(
        0xE000_0000,
        0x100,
        "spu_reserved",
        PageSize::Page64K,
        RegionAccess::ReservedStrict,
    )])
    .unwrap();
    let err = mem.read_checked(range(0xE000_0000, 4)).unwrap_err();
    assert_eq!(
        err,
        MemError::ReservedStrictRead {
            addr: 0xE000_0000,
            region: "spu_reserved",
        }
    );
}

#[test]
fn read_checked_bumps_provisional_counter_for_reserved_zero_readable() {
    let mem = GuestMemory::from_regions(vec![Region::with_access(
        0xC000_0000,
        0x100,
        "rsx",
        PageSize::Page64K,
        RegionAccess::ReservedZeroReadable,
    )])
    .unwrap();
    assert_eq!(mem.provisional_read_count(), 0);
    let bytes = mem.read_checked(range(0xC000_0000, 8)).unwrap();
    assert_eq!(*bytes, [0u8; 8]);
    assert_eq!(mem.provisional_read_count(), 1);
}

#[test]
fn containing_region_rejects_straddle_across_adjacent_regions() {
    let mem = GuestMemory::from_regions(vec![
        Region::new(0, 0x100, "a", PageSize::Page64K),
        Region::new(0x100, 0x100, "b", PageSize::Page64K),
    ])
    .unwrap();
    assert!(mem.containing_region(0xF0, 0x20).is_none());
}

#[test]
fn content_hash_is_idempotent_without_writes() {
    let mem = GuestMemory::new(16);
    let h1 = mem.content_hash();
    let h2 = mem.content_hash();
    let h3 = mem.content_hash();
    assert_eq!(h1, h2);
    assert_eq!(h2, h3);
}

#[test]
fn reset_for_reuse_zeroes_touched_bytes_and_matches_fresh_hash() {
    let fresh = GuestMemory::new(0x4000).content_hash();
    let mut mem = GuestMemory::new(0x4000);
    mem.apply_commit(range(0x10, 4), &[1, 2, 3, 4]).unwrap();
    mem.apply_commit(range(0x2000, 4), &[5, 6, 7, 8]).unwrap();
    assert_ne!(mem.content_hash(), fresh);
    mem.reset_for_reuse();
    assert_eq!(mem.content_hash(), fresh);
    assert_eq!(mem.read(range(0x10, 4)).as_deref().unwrap(), &[0; 4]);
    assert_eq!(mem.read(range(0x2000, 4)).as_deref().unwrap(), &[0; 4]);
}

#[test]
fn reset_for_reuse_is_idempotent_on_clean_memory() {
    let mut mem = GuestMemory::new(0x4000);
    let h = mem.content_hash();
    mem.reset_for_reuse();
    mem.reset_for_reuse();
    assert_eq!(mem.content_hash(), h);
}

#[test]
fn reset_for_reuse_clears_dirty_set_between_resets() {
    let mut mem = GuestMemory::new(0x4000);
    mem.apply_commit(range(0x0, 4), &[1, 2, 3, 4]).unwrap();
    mem.reset_for_reuse();
    mem.apply_commit(range(0x2000, 4), &[9, 9, 9, 9]).unwrap();
    assert_eq!(
        mem.read(range(0x2000, 4)).as_deref().unwrap(),
        &[9, 9, 9, 9]
    );
    mem.reset_for_reuse();
    assert_eq!(mem.read(range(0x2000, 4)).as_deref().unwrap(), &[0; 4]);
}

#[test]
fn reset_for_reuse_across_multiple_regions() {
    let mut mem = GuestMemory::from_regions(vec![
        Region::new(0, 0x2000, "low", PageSize::Page64K),
        Region::new(0x4000, 0x2000, "high", PageSize::Page64K),
    ])
    .unwrap();
    let fresh = mem.content_hash();
    mem.apply_commit(range(0x100, 4), &[1, 2, 3, 4]).unwrap();
    mem.apply_commit(range(0x4100, 4), &[5, 6, 7, 8]).unwrap();
    assert_ne!(mem.content_hash(), fresh);
    mem.reset_for_reuse();
    assert_eq!(mem.content_hash(), fresh);
}

#[test]
fn content_hash_invariant_under_write_then_zero_back() {
    let fresh = GuestMemory::new(0x4000).content_hash();
    let mut mem = GuestMemory::new(0x4000);
    mem.apply_commit(range(0x100, 4), &[1, 2, 3, 4]).unwrap();
    assert_ne!(mem.content_hash(), fresh);
    mem.apply_commit(range(0x100, 4), &[0, 0, 0, 0]).unwrap();
    assert_eq!(
        mem.content_hash(),
        fresh,
        "all-zero pages in the dirty set must contribute the same as clean pages",
    );
}

#[test]
fn content_hash_invariant_under_pool_reuse_vs_fresh() {
    let mut fresh = GuestMemory::new(0x4000);
    fresh.apply_commit(range(0x100, 4), &[1, 2, 3, 4]).unwrap();
    let fresh_h = fresh.content_hash();

    let mut pooled = GuestMemory::new(0x4000);
    pooled.apply_commit(range(0x800, 4), &[9, 9, 9, 9]).unwrap();
    pooled.reset_for_reuse();
    pooled.apply_commit(range(0x100, 4), &[1, 2, 3, 4]).unwrap();
    let pooled_h = pooled.content_hash();

    assert_eq!(
        fresh_h, pooled_h,
        "same byte state via pool vs. fresh allocation must hash identically",
    );
}

#[test]
#[should_panic(expected = "unique ownership")]
fn reset_for_reuse_panics_when_arc_is_shared() {
    let mut mem = GuestMemory::new(0x4000);
    mem.apply_commit(range(0, 4), &[1, 2, 3, 4]).unwrap();
    let _snap = mem.clone();
    mem.reset_for_reuse();
}

#[test]
fn a_region_running_past_the_end_of_the_address_space_is_not_an_overlap() {
    // Nothing is in the way; the region simply does not fit. Region::end
    // saturates, so without the check this is admitted with an
    // unaddressable tail.
    let err = GuestMemory::from_regions(vec![Region::new(
        u64::MAX - 0xFF,
        0x200,
        "past_the_end",
        PageSize::Page64K,
    )])
    .unwrap_err();
    assert_eq!(
        err,
        MemError::RegionOverflow {
            base: u64::MAX - 0xFF,
            size: 0x200,
        }
    );

    let mut mem = GuestMemory::from_regions(vec![]).unwrap();
    let err = mem
        .install_region(u64::MAX - 0xFF, 0x200, "past_the_end", PageSize::Page64K)
        .unwrap_err();
    assert_eq!(
        err,
        MemError::RegionOverflow {
            base: u64::MAX - 0xFF,
            size: 0x200,
        }
    );
}

#[test]
fn a_region_ending_exactly_at_the_top_of_the_address_space_is_accepted() {
    // The exclusive end must stay representable, matching ByteRange.
    let mem = GuestMemory::from_regions(vec![Region::new(
        u64::MAX - 0x100,
        0x100,
        "top",
        PageSize::Page64K,
    )])
    .unwrap();
    assert_eq!(mem.regions().count(), 1);
}

fn reserved_layout() -> GuestMemory {
    GuestMemory::from_regions(vec![
        Region::new(0, 0x100, "flat", PageSize::Page64K),
        Region::with_access(
            0xC000_0000,
            0x1000,
            "rsx",
            PageSize::Page64K,
            RegionAccess::ReservedZeroReadable,
        ),
    ])
    .unwrap()
}

#[test]
fn a_reserved_read_is_logged_by_address_and_drained_once() {
    let mem = reserved_layout();
    let word = ByteRange::new(GuestAddr::new(0xC000_0010), 4).unwrap();
    let dword = ByteRange::new(GuestAddr::new(0xC000_0020), 8).unwrap();
    let ordinary = ByteRange::new(GuestAddr::new(0), 4).unwrap();
    mem.read(word);
    mem.read(word);
    mem.read(dword);
    mem.read(ordinary);
    assert_eq!(mem.provisional_read_count(), 3);
    assert_eq!(
        mem.drain_provisional_reads(),
        vec![
            ProvisionalRead {
                addr: 0xC000_0010,
                len: 4,
                hits: 2,
            },
            ProvisionalRead {
                addr: 0xC000_0020,
                len: 8,
                hits: 1,
            },
        ]
    );
    assert!(
        mem.drain_provisional_reads().is_empty(),
        "a drain empties the log"
    );
    assert_eq!(
        mem.provisional_read_count(),
        3,
        "the running count survives the drain"
    );
}

#[test]
fn a_region_view_logs_reads_only_when_its_region_is_provisional() {
    let mem = reserved_layout();
    let views: Vec<RegionView<'_>> = mem.region_views().collect();
    assert_eq!(views.len(), 2);
    assert!(
        views[0].provisional.is_none(),
        "ReadWrite views are unlogged"
    );
    assert!(views[1].provisional.is_some());
    views[0].note_read(0x10, 4);
    views[1].note_read(0xC000_0100, 4);
    assert_eq!(
        mem.drain_provisional_reads(),
        vec![ProvisionalRead {
            addr: 0xC000_0100,
            len: 4,
            hits: 1,
        }]
    );
    assert_eq!(mem.provisional_read_count(), 1);
}

#[test]
fn a_provisional_read_of_four_gib_or_more_logs_a_saturated_length_rather_than_wrapping() {
    let mem = reserved_layout();
    // 0x1_0000_0004 wraps to 4 under `as u32`; a saturated length is
    // distinguishable from a genuine 4-byte read.
    mem.note_provisional_read(0xC000_0000, u64::from(u32::MAX) + 5);
    mem.note_provisional_read(0xC000_0000, 4);
    assert_eq!(
        mem.drain_provisional_reads(),
        vec![
            ProvisionalRead {
                addr: 0xC000_0000,
                len: 4,
                hits: 1,
            },
            ProvisionalRead {
                addr: 0xC000_0000,
                len: u32::MAX,
                hits: 1,
            },
        ]
    );
}

#[test]
fn reset_for_reuse_clears_the_provisional_log_and_count() {
    let mut mem = reserved_layout();
    mem.read(ByteRange::new(GuestAddr::new(0xC000_0000), 4).unwrap());
    mem.reset_for_reuse();
    assert!(mem.drain_provisional_reads().is_empty());
    assert_eq!(mem.provisional_read_count(), 0);
}
