//! A region in pieces: which writes take host memory, what a read across
//! pieces gives, and the hash, snapshot, reset, views and fetch of the
//! pieces.

use super::backing::PIECE_BYTES;
use super::*;
use crate::{ByteRange, GuestAddr};

const BASE: u64 = 0x4000_0000;
const PIECE: u64 = PIECE_BYTES as u64;
/// Three pieces, and a fourth that is one page long.
const SIZE: usize = 3 * PIECE_BYTES + RESET_PAGE_SIZE;

fn in_pieces() -> GuestMemory {
    GuestMemory::from_regions(vec![Region::in_pieces(
        BASE,
        SIZE,
        "pieces",
        PageSize::Page1M,
    )])
    .expect("one region")
}

fn range(offset: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(BASE + offset), len).expect("valid range")
}

fn write(mem: &mut GuestMemory, offset: u64, bytes: &[u8]) {
    mem.apply_commit(range(offset, bytes.len() as u64), bytes)
        .expect("a write inside the region");
}

fn stored(mem: &GuestMemory) -> usize {
    match &mem.regions[0].backing {
        Backing::Pieces(pieces) => pieces.stored(),
        Backing::Flat(_) => panic!("a flat region"),
    }
}

/// The memory of [`in_pieces`], with its region in one run.
fn in_one_run() -> GuestMemory {
    let region = Region::new(BASE, SIZE, "flat", PageSize::Page1M);
    GuestMemory::from_regions(vec![region]).expect("one region")
}

#[test]
fn an_access_across_pieces_reaches_each_and_stores_only_those_with_a_nonzero_byte() {
    let mut three = vec![0_u8; PIECE_BYTES + 8];
    three[..4].fill(1);
    three[PIECE_BYTES + 4..].fill(2);
    for (bytes, pieces) in [
        (vec![1, 2, 3, 4, 0, 0, 0, 0], 1),
        (vec![0, 0, 0, 0, 5, 6, 7, 8], 1),
        (vec![1, 2, 3, 4, 5, 6, 7, 8], 2),
        // The middle one of three pieces gets zeros only.
        (three, 2),
    ] {
        let mut mem = in_pieces();
        write(&mut mem, PIECE - 4, &bytes);
        // Each stored part lies in one page.
        assert_eq!(
            (stored(&mem), mem.dirty_page_count()),
            (pieces, pieces as u64)
        );
        let read = mem.read(range(PIECE - 6, bytes.len() as u64 + 4));
        let mut want = vec![0; bytes.len() + 4];
        want[2..bytes.len() + 2].copy_from_slice(&bytes);
        assert!(read.as_deref() == Some(&want[..]), "{pieces} pieces");

        let mut flat = in_one_run();
        write(&mut flat, PIECE - 4, &bytes);
        assert_eq!(mem.content_hash(), flat.content_hash());
    }
}

#[test]
fn a_read_inside_one_piece_borrows_and_a_read_past_the_region_is_refused() {
    let mut mem = in_pieces();
    write(&mut mem, PIECE, &[9]);
    for offset in [0, PIECE, 3 * PIECE + RESET_PAGE_SIZE as u64 - 4] {
        let read = mem.read(range(offset, 4));
        assert!(matches!(read, Some(Cow::Borrowed(_))), "{offset:#x}");
    }
    assert!(mem.read(range(SIZE as u64 - 4, 8)).is_none());
}

#[test]
fn zeros_take_no_storage_until_another_byte_makes_the_piece() {
    let mut mem = in_pieces();
    write(&mut mem, 0, &vec![0; SIZE]);
    assert_eq!((stored(&mem), mem.dirty_page_count()), (0, 0));

    write(&mut mem, PIECE + 0x20, &[7]);
    assert_eq!((stored(&mem), mem.dirty_page_count()), (1, 1));
    write(&mut mem, PIECE + 0x20, &[0]);
    assert_eq!(mem.read(range(PIECE + 0x20, 1)).as_deref(), Some(&[0][..]));
}

#[test]
fn the_hash_is_the_same_for_untouched_zeroed_and_rezeroed_pages_and_for_a_flat_region() {
    let untouched = in_pieces().content_hash();

    let mut zeroed = in_pieces();
    write(&mut zeroed, 0, &vec![0; SIZE]);
    assert_eq!(zeroed.content_hash(), untouched);

    let mut rezeroed = in_pieces();
    write(&mut rezeroed, 2 * PIECE, &[7; 16]);
    let written = rezeroed.content_hash();
    assert_ne!(written, untouched);
    write(&mut rezeroed, 2 * PIECE, &[0; 16]);
    assert_eq!(rezeroed.content_hash(), untouched);

    let mut flat = in_one_run();
    assert_eq!(flat.content_hash(), untouched);
    write(&mut flat, 2 * PIECE, &[7; 16]);
    assert_eq!(flat.content_hash(), written);
}

#[test]
fn a_clone_keeps_its_bytes_and_a_write_copies_only_the_piece_it_reaches() {
    let mut mem = in_pieces();
    write(&mut mem, 0, &[1]);
    write(&mut mem, PIECE, &[2]);
    let hash = mem.content_hash();
    let snapshot = mem.clone();

    write(&mut mem, PIECE, &[3]);
    write(&mut mem, 2 * PIECE, &[4]);
    assert_eq!((stored(&snapshot), stored(&mem)), (2, 3));
    assert_eq!(snapshot.read(range(PIECE, 1)).as_deref(), Some(&[2][..]));
    // The clone holds the cached digest, so this one reads its bytes.
    assert_eq!(snapshot.content_hash_from_scratch(), hash);
    let shares = |piece: u64| {
        let at = |m: &GuestMemory| m.read(range(piece * PIECE, 1)).unwrap().as_ptr();
        at(&mem) == at(&snapshot)
    };
    assert_eq!([shares(0), shares(1)], [true, false]);
}

#[test]
fn a_deep_copy_holds_the_same_bytes_and_marks_in_storage_of_its_own() {
    let last = SIZE as u64 - 1;
    // The mark of a window names the reserved region that it came from.
    let window = Some(("host", RegionAccess::ReservedStrict));
    for (row, mut mem) in [("in pieces", in_pieces()), ("in one run", in_one_run())] {
        write(&mut mem, PIECE + 0x1234, &[7]);
        write(&mut mem, last, &[9]);
        mem.regions[0].caching_inhibited = true;
        mem.regions[0].window = window;
        let hash = mem.content_hash();
        let copy = GuestMemory::from_regions(vec![mem.regions[0].deep_copy()]);
        let copy = copy.expect("one region");
        assert_eq!(mem.content_hash_from_scratch(), hash, "{row}: the source");
        for side in [&mem, &copy] {
            let region = &side.regions[0];
            let marks = (region.is_caching_inhibited(), region.window);
            assert_eq!(marks, (true, window), "{row}");
        }
        assert!(
            copy.regions[0].bytes() == mem.regions[0].bytes(),
            "{row}: the bytes differ"
        );
        assert_eq!(copy.content_hash(), hash, "{row}");
        for offset in [PIECE + 0x1234, last] {
            let at = |m: &GuestMemory| m.read(range(offset, 1)).unwrap().as_ptr();
            assert_ne!(at(&copy), at(&mem), "{row}: {offset:#x}");
        }
        if let Backing::Pieces(pieces) = &copy.regions[0].backing {
            assert_eq!(pieces.stored(), 2);
        }
        assert_eq!(
            matches!(copy.regions[0].backing, Backing::Pieces(_)),
            row == "in pieces"
        );

        // A region in one run refuses a reset while a clone shares its bytes.
        mem.reset_for_reuse();
        assert_eq!(copy.content_hash_from_scratch(), hash, "{row}");
    }
}

#[test]
fn a_reset_drops_the_pieces_while_a_clone_still_holds_them() {
    let mut mem = in_pieces();
    let untouched = mem.content_hash();
    write(&mut mem, PIECE, &[2]);
    let snapshot = mem.clone();
    mem.reset_for_reuse();
    assert_eq!((stored(&mem), mem.dirty_page_count()), (0, 0));
    assert_eq!(mem.read(range(PIECE, 1)).as_deref(), Some(&[0][..]));
    assert_eq!(mem.content_hash(), untouched);
    assert_eq!(snapshot.read(range(PIECE, 1)).as_deref(), Some(&[2][..]));
}

#[test]
fn the_views_of_a_range_are_the_pieces_that_it_reaches() {
    let mut mem = in_pieces();
    write(&mut mem, PIECE, &[2]);
    let places = |start: u64, end: u64| -> Vec<(u64, usize)> {
        mem.region_views_in(BASE + start, BASE + end)
            .map(|view| (view.base - BASE, view.bytes.len()))
            .collect()
    };
    let whole = [
        (0, PIECE_BYTES),
        (PIECE, PIECE_BYTES),
        (2 * PIECE, PIECE_BYTES),
        (3 * PIECE, RESET_PAGE_SIZE),
    ];
    assert_eq!(places(0, SIZE as u64), whole);
    assert_eq!(places(PIECE, 2 * PIECE), whole[1..2]);
    assert_eq!(places(PIECE - 1, PIECE + 1), whole[..2]);
    assert_eq!(places(PIECE + 8, PIECE + 8), whole[..0], "an empty range");
    let all: Vec<_> = mem.region_views().map(|view| view.base - BASE).collect();
    assert_eq!(all, whole.map(|(base, _)| base));

    // A floor inside the second piece cuts that piece.
    mem.unmap_below(BASE + PIECE + 0x20);
    let above: Vec<_> = mem
        .region_views()
        .map(|view| (view.base - BASE, view.bytes.len()))
        .collect();
    let cut = (PIECE + 0x20, PIECE_BYTES - 0x20);
    assert_eq!(above, [cut, whole[2], whole[3]]);
}

#[test]
fn a_fetch_gets_the_piece_that_holds_the_pc() {
    // Fetches at `start + 8`, in the piece at `[start, end)`.
    let check = |mem: &GuestMemory, start: u64, end: u64, byte: u8| {
        let code = mem.fetch_code(BASE + start + 8).expect("a fetchable piece");
        let piece = (BASE + start, BASE + end);
        assert_eq!((code.span, code.base), (piece, piece.0));
        assert_eq!(
            (code.bytes.len() as u64, code.bytes[8]),
            (end - start, byte)
        );
    };
    let mut mem = in_pieces();
    write(&mut mem, PIECE + 8, &[7]);
    check(&mem, PIECE, 2 * PIECE, 7);
    // The last piece is one page long, before and after it has storage.
    check(&mem, 3 * PIECE, SIZE as u64, 0);
    write(&mut mem, 3 * PIECE + 8, &[9]);
    check(&mem, 3 * PIECE, SIZE as u64, 9);
}

#[test]
fn the_slice_at_address_0_of_a_region_in_pieces_is_its_first_piece() {
    let at_0 = |size: usize| {
        let region = Region::in_pieces(0, size, "at 0", PageSize::Page1M);
        GuestMemory::from_regions(vec![region]).expect("one region")
    };
    assert!(at_0(0).as_bytes().is_empty());
    let mut mem = at_0(SIZE);
    let byte = ByteRange::new(GuestAddr::new(8), 1).expect("valid range");
    mem.apply_commit(byte, &[7])
        .expect("a write inside the region");
    assert_eq!((mem.as_bytes().len(), mem.as_bytes()[8]), (PIECE_BYTES, 7));
}
