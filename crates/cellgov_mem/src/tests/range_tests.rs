//! ByteRange construction, containment, and overlap including u64-boundary cases.

use super::*;

fn r(start: u64, length: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(start), length).expect("range fits")
}

#[test]
fn construction_basic() {
    let br = r(0x1000, 0x80);
    assert_eq!(br.start(), GuestAddr::new(0x1000));
    assert_eq!(br.length(), 0x80);
    assert_eq!(br.end(), GuestAddr::new(0x1080));
    assert!(!br.is_empty());
}

#[test]
fn empty_range_is_representable() {
    let br = r(0x1000, 0);
    assert!(br.is_empty());
    assert_eq!(br.start(), br.end());
}

#[test]
fn construction_overflow_is_none() {
    let res = ByteRange::new(GuestAddr::new(u64::MAX), 1);
    assert_eq!(res, None);
}

#[test]
fn construction_at_max_zero_length_is_ok() {
    let res = ByteRange::new(GuestAddr::new(u64::MAX), 0);
    assert!(res.is_some());
}

#[test]
fn end_at_u64_max_zero_length() {
    let br = r(u64::MAX, 0);
    assert_eq!(br.end(), GuestAddr::new(u64::MAX));
}

#[test]
fn overlap_near_u64_max() {
    // a = [MAX-0x100, MAX-0x80), b = [MAX-0x80, MAX): adjacent.
    let a = ByteRange::new(GuestAddr::new(u64::MAX - 0x100), 0x80).unwrap();
    let b = ByteRange::new(GuestAddr::new(u64::MAX - 0x80), 0x80).unwrap();
    assert!(!a.overlaps(b));
    // a = [MAX-0x100, MAX-0x80), c = [MAX-0xC0, MAX-0x40): c starts
    // inside a, so they share the bytes [MAX-0xC0, MAX-0x80).
    let c = ByteRange::new(GuestAddr::new(u64::MAX - 0xC0), 0x80).unwrap();
    assert!(a.overlaps(c));
}

/// One `contains_addr` case: (name, range (start, length), address, expected).
const CONTAINS_ADDR: &[(&str, (u64, u64), u64, bool)] = &[
    ("first byte", (0x100, 0x10), 0x100, true),
    ("middle byte", (0x100, 0x10), 0x108, true),
    ("last byte", (0x100, 0x10), 0x10f, true),
    ("end is exclusive", (0x100, 0x10), 0x110, false),
    ("byte below the start", (0x100, 0x10), 0xff, false),
    ("empty range at its start", (0x100, 0), 0x100, false),
];

#[test]
fn contains_addr_matrix() {
    assert_eq!(CONTAINS_ADDR.len(), 6);
    for &(name, (start, length), addr, expected) in CONTAINS_ADDR {
        assert_eq!(
            r(start, length).contains_addr(GuestAddr::new(addr)),
            expected,
            "{name}: r({start:#x}, {length:#x}).contains_addr({addr:#x})"
        );
    }
}

/// One overlap case: (name, a (start, length), b (start, length), expected).
type OverlapCase = (&'static str, (u64, u64), (u64, u64), bool);

const OVERLAPS: &[OverlapCase] = &[
    ("partial overlap", (0x100, 0x20), (0x110, 0x20), true),
    (
        "one contains the other",
        (0x100, 0x100),
        (0x140, 0x10),
        true,
    ),
    ("identical ranges", (0x100, 0x20), (0x100, 0x20), true),
    ("adjacent", (0x100, 0x10), (0x110, 0x10), false),
    ("disjoint", (0x100, 0x10), (0x200, 0x10), false),
    (
        "empty inside a non-empty range",
        (0x100, 0x10),
        (0x108, 0),
        false,
    ),
    (
        "two empty ranges at one address",
        (0x100, 0),
        (0x100, 0),
        false,
    ),
];

#[test]
fn overlap_matrix_is_symmetric() {
    assert_eq!(OVERLAPS.len(), 7);
    for &(name, (a_start, a_len), (b_start, b_len), expected) in OVERLAPS {
        let (a, b) = (r(a_start, a_len), r(b_start, b_len));
        assert_eq!(
            a.overlaps(b),
            expected,
            "{name}: r({a_start:#x}, {a_len:#x}).overlaps(r({b_start:#x}, {b_len:#x}))"
        );
        assert_eq!(
            b.overlaps(a),
            expected,
            "{name}: r({b_start:#x}, {b_len:#x}).overlaps(r({a_start:#x}, {a_len:#x}))"
        );
    }
}

#[test]
fn contiguous_u32_round_trips_basic_inputs() {
    let br = ByteRange::contiguous_u32(0x1000, 0x80);
    assert_eq!(br.start(), GuestAddr::new(0x1000));
    assert_eq!(br.length(), 0x80);
    assert_eq!(br.end(), GuestAddr::new(0x1080));
}

#[test]
fn contiguous_u32_handles_u32_max_endpoints() {
    // u32::MAX + u32::MAX = 0x1_FFFF_FFFE, well below u64::MAX.
    let br = ByteRange::contiguous_u32(u32::MAX, u32::MAX);
    assert_eq!(br.start(), GuestAddr::new(u32::MAX as u64));
    assert_eq!(br.length(), u32::MAX as u64);
    assert_eq!(br.end(), GuestAddr::new(0x1_FFFF_FFFE));
}

#[test]
fn contiguous_u32_zero_length_at_max() {
    let br = ByteRange::contiguous_u32(u32::MAX, 0);
    assert!(br.is_empty());
    assert_eq!(br.end(), GuestAddr::new(u32::MAX as u64));
}
