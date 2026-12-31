use super::*;
use crate::{GuestAddr, StagedWrite, StagingMemory};

const ORIGIN: UnsourcedOrigin = UnsourcedOrigin {
    hypercall: 67,
    what: "a copy of a register",
};
const OTHER: UnsourcedOrigin = UnsourcedOrigin {
    hypercall: 66,
    what: "a copy of another register",
};

fn range(at: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(at), len).unwrap()
}

/// 16 KB from 0 with 0x11 in each byte of `[0x1000, 0x1100)`.
fn memory() -> GuestMemory {
    let mut mem = GuestMemory::new(0x4000);
    mem.apply_commit(range(0x1000, 0x100), &[0x11; 0x100])
        .unwrap();
    mem
}

/// [`memory`] with the bytes `[0x1020, 0x1028)` unsourced.
fn marked() -> GuestMemory {
    let mut mem = memory();
    mem.mark_unsourced(range(0x1020, 8), ORIGIN).unwrap();
    mem
}

/// Makes a device of `mem` own `[0x1080, 0x1088)`.
fn own_eight_bytes(mem: &mut GuestMemory) {
    const SPAN: u64 = 0x240_0381_0000;
    fn keep(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
        true
    }
    fn owned(_: &[RegisterWord]) -> OwnedBytes {
        OwnedBytes::Range(range(0x1080, 8))
    }
    mem.declare_unmodelled(SPAN, 0x1_0000).unwrap();
    mem.declare_registers(&[(SPAN, RegisterWord::UNKNOWN)], keep)
        .unwrap();
    mem.declare_register_owner(SPAN, owned).unwrap();
}

/// The base and the length of each view of `mem`, up to 16 views. No test
/// expects that many, so a walk over the views that has no end fails.
fn views(mem: &GuestMemory) -> Vec<(u64, u64)> {
    mem.region_views()
        .take(16)
        .map(|view| (view.base, view.bytes.len() as u64))
        .collect()
}

#[test]
fn a_read_that_touches_an_unsourced_byte_names_the_first_one_and_its_origin() {
    let mem = marked();
    let rows = [
        (0x1020, 8, Some(0x1020)),
        (0x101E, 4, Some(0x1020)),
        (0x1025, 1, Some(0x1025)),
        (0x1027, 4, Some(0x1027)),
        (0x1000, 0x100, Some(0x1020)),
        (0x101C, 4, None),
        (0x1028, 4, None),
    ];
    for (at, len, first) in rows {
        let refused = first.map(|addr| MemError::Unsourced {
            addr,
            origin: ORIGIN,
        });
        let read = mem.read_checked(range(at, len));
        assert_eq!(read.err(), refused, "{at:#x}+{len}");
        let held = first.map(|addr| (addr, ORIGIN));
        assert_eq!(mem.unsourced_byte(at, len), held, "{at:#x}+{len}");
    }
    assert_eq!(mem.unsourced_byte(0x1022, 0), None);
    let text = mem.read_checked(range(0x1020, 1)).unwrap_err().to_string();
    assert_eq!(
        text,
        "not modelled: the value of the byte at real 0x0000000000001020, \
         where hypercall 67 left a copy of a register"
    );
}

#[test]
fn a_later_write_ends_the_mark_of_the_bytes_it_reaches() {
    type Pair = (u64, u64);
    // The write, and the unsourced runs that are left of [0x1020, 0x1028).
    let rows: [(Pair, &[Pair]); 6] = [
        ((0x1020, 8), &[]),
        ((0x1000, 0x100), &[]),
        ((0x1020, 2), &[(0x1022, 0x1028)]),
        ((0x1026, 4), &[(0x1020, 0x1026)]),
        ((0x1022, 2), &[(0x1020, 0x1022), (0x1024, 0x1028)]),
        ((0x1028, 4), &[(0x1020, 0x1028)]),
    ];
    for ((at, len), left) in rows {
        let bytes = vec![0x22; len as usize];
        let mut direct = marked();
        direct.apply_commit(range(at, len), &bytes).unwrap();
        let mut drained = marked();
        let mut staging = StagingMemory::new();
        staging.stage(StagedWrite::new(range(at, len), &bytes));
        staging.drain_into(&mut drained).unwrap();
        for mem in [direct, drained] {
            let unsourced: Vec<u64> = (0x1000..0x1100)
                .filter(|&byte| mem.unsourced_byte(byte, 1).is_some())
                .collect();
            let expected: Vec<u64> = left.iter().flat_map(|&(s, e)| s..e).collect();
            assert_eq!(unsourced, expected, "{at:#x}+{len}");
        }
    }
}

#[test]
fn a_write_over_two_marks_keeps_the_outer_part_of_each_with_its_origin() {
    let mut mem = marked();
    mem.mark_unsourced(range(0x1030, 8), OTHER).unwrap();
    mem.apply_commit(range(0x1024, 0x10), &[0x22; 0x10])
        .unwrap();
    assert_eq!(mem.unsourced_byte(0x1000, 0x24), Some((0x1020, ORIGIN)));
    assert_eq!(mem.unsourced_byte(0x1024, 0x10), None);
    assert_eq!(mem.unsourced_byte(0x1024, 0x100), Some((0x1034, OTHER)));
}

#[test]
fn a_second_mark_gives_its_bytes_the_later_origin() {
    let mut mem = marked();
    mem.mark_unsourced(range(0x1022, 2), OTHER).unwrap();
    let origins = [0x1020, 0x1022, 0x1024].map(|at| mem.unsourced_byte(at, 1));
    assert_eq!(
        origins,
        [
            Some((0x1020, ORIGIN)),
            Some((0x1022, OTHER)),
            Some((0x1024, ORIGIN))
        ]
    );
}

#[test]
fn the_views_leave_out_the_unsourced_bytes_and_no_other() {
    let mut mem = marked();
    assert_eq!(views(&mem), [(0, 0x1020), (0x1028, 0x2FD8)]);
    mem.mark_unsourced(range(0x1028, 8), OTHER).unwrap();
    mem.mark_unsourced(range(0, 8), OTHER).unwrap();
    mem.mark_unsourced(range(0x3FF8, 8), OTHER).unwrap();
    assert_eq!(views(&mem), [(8, 0x1018), (0x1030, 0x2FC8)]);
    let bytes = mem.region_views().next().expect("a view").bytes;
    assert_eq!(bytes[0x1000 - 8], 0x11);

    // A device owns eight bytes between two marks.
    let mut both = marked();
    own_eight_bytes(&mut both);
    both.mark_unsourced(range(0x1100, 8), OTHER).unwrap();
    assert_eq!(
        views(&both),
        [
            (0, 0x1020),
            (0x1028, 0x58),
            (0x1088, 0x78),
            (0x1108, 0x2EF8)
        ]
    );
}

#[test]
fn a_fetch_span_ends_at_an_unsourced_byte() {
    let mem = marked();
    let refused = |addr| Err(FetchRefusal::Unsourced { addr });
    let rows = [
        (0x1000, Ok((0, 0x1020))),
        (0x1020, refused(0x1020)),
        (0x1024, refused(0x1024)),
        (0x1028, Ok((0x1028, 0x4000))),
    ];
    for (pc, span) in rows {
        assert_eq!(mem.fetch_span(pc), span, "{pc:#x}");
    }

    // A mark in one region bounds no span of another.
    let mut two = GuestMemory::from_regions(vec![
        Region::new(0, 0x4000, "low", PageSize::Page4K),
        Region::new(0x1_0000, 0x4000, "high", PageSize::Page4K),
    ])
    .unwrap();
    two.mark_unsourced(range(0x1020, 8), ORIGIN).unwrap();
    two.mark_unsourced(range(0x1_1020, 8), ORIGIN).unwrap();
    assert_eq!(two.fetch_span(0x2000), Ok((0x1028, 0x4000)));
    assert_eq!(two.fetch_span(0x1_0000), Ok((0x1_0000, 0x1_1020)));
}

#[test]
fn the_hash_covers_where_the_unsourced_bytes_are_and_nothing_else_of_them() {
    let mut zeroed = memory();
    zeroed.apply_commit(range(0x1020, 8), &[0; 8]).unwrap();
    let known = zeroed.content_hash();
    let mem = marked();
    assert_ne!(mem.content_hash(), known);
    assert_eq!(mem.content_hash(), mem.content_hash_from_scratch());

    let mut other = GuestMemory::new(0x4000);
    other
        .apply_commit(range(0x1000, 0x100), &[0x11; 0x100])
        .unwrap();
    other.apply_commit(range(0x1020, 8), &[0x33; 8]).unwrap();
    other.mark_unsourced(range(0x1024, 4), OTHER).unwrap();
    other.mark_unsourced(range(0x1020, 4), ORIGIN).unwrap();
    assert_eq!(other.content_hash(), mem.content_hash());

    let mut shorter = memory();
    shorter.apply_commit(range(0x1020, 8), &[0; 8]).unwrap();
    shorter.mark_unsourced(range(0x1020, 4), ORIGIN).unwrap();
    assert_ne!(shorter.content_hash(), mem.content_hash());

    let mut later = memory();
    later.apply_commit(range(0x1020, 8), &[0; 8]).unwrap();
    later.mark_unsourced(range(0x1024, 4), ORIGIN).unwrap();
    assert_ne!(later.content_hash(), mem.content_hash());

    let mut ended = marked();
    ended.apply_commit(range(0x1020, 8), &[0; 8]).unwrap();
    assert_eq!(ended.content_hash(), known);
}

#[test]
fn a_mark_that_the_regions_refuse_changes_nothing() {
    let mut mem = memory();
    let before = mem.content_hash();
    for (at, len) in [(0, u64::MAX), (0x3FFC, 8)] {
        let refused = mem.mark_unsourced(range(at, len), ORIGIN);
        assert!(matches!(refused, Err(MemError::Unmapped(_))), "{refused:?}");
        assert_eq!(mem.unsourced_byte(0, 0x4000), None);
        assert_eq!(mem.content_hash(), before);
    }
    mem.mark_unsourced(range(0x1020, 0), ORIGIN).unwrap();
    assert_eq!(mem.content_hash(), before);
}

#[test]
fn a_region_that_goes_takes_its_marks_with_it() {
    let mut reset = marked();
    reset.reset_for_reuse();
    assert_eq!(reset.unsourced_byte(0, 0x4000), None);

    let mut removed = marked();
    removed.remove_region(0, 0x4000).unwrap();
    removed
        .install_region(0, 0x4000, "fresh", PageSize::Page4K)
        .unwrap();
    assert_eq!(removed.unsourced_byte(0, 0x4000), None);

    let strict = RegionAccess::ReservedStrict;
    let reserved = Region::with_access(0, 0x4000, "reserved", PageSize::Page4K, strict);
    let mut mem = GuestMemory::from_regions(vec![reserved]).unwrap();
    mem.map_window(0x1000, 0x1000, "window").unwrap();
    mem.mark_unsourced(range(0x1020, 8), ORIGIN).unwrap();
    mem.unmap_window(0x1000).unwrap();
    assert_eq!(mem.unsourced_byte(0, 0x4000), None);
}
