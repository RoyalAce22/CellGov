use super::*;
use crate::hw::ppu_mmu::PPE_PTE_LP;

/// The page shifts the 4.93 kernel passes to hypercall 2
/// [OFW-4.93 lv2_kernel a:0x800000000005dcc0-0x800000000005dce4]: 16 and
/// 20.
const KERNEL_PAGE_SHIFTS: u64 = 0x1014_0000_0000_0000;

/// The address the hash rows use: VSID 0x123, page 0x4567 of 4 KB in the
/// segment.
const ADDRESS: u64 = 0x0000_0012_3456_7000;

#[test]
fn the_r4_refusal_covers_the_bits_whose_leading_zero_count_is_below_15() {
    // 79 less the leading zero count reaches 65 at a count of 14.
    assert_eq!(INVALIDATE_HTAB_HIGH_RESERVED.leading_zeros(), 0);
    assert_eq!((!INVALIDATE_HTAB_HIGH_RESERVED).leading_zeros(), 15);
    assert_eq!(INVALIDATE_HTAB_HIGH_RESERVED.count_ones(), 15);
}

#[test]
fn the_offset_mask_shifts_by_the_low_7_bits_of_r7() {
    let cases = [
        (0, 0),
        (12, 0xFFF),
        (16, 0xFFFF),
        (63, 0x7FFF_FFFF_FFFF_FFFF),
        (64, u64::MAX),
        (127, u64::MAX),
        (128 + 12, 0xFFF),
    ];
    for (r7, mask) in cases {
        assert_eq!(invalidate_offset_mask(r7), mask, "r7 {r7}");
    }
}

#[test]
fn r7_selects_small_pages_or_the_first_equal_page_shift_within_the_count() {
    let cases = [
        (12, 2, KERNEL_PAGE_SHIFTS, Some(InvalidatePages::Small)),
        (12, 0, 0, Some(InvalidatePages::Small)),
        (
            16,
            2,
            KERNEL_PAGE_SHIFTS,
            Some(InvalidatePages::Large { index: 0 }),
        ),
        (
            20,
            2,
            KERNEL_PAGE_SHIFTS,
            Some(InvalidatePages::Large { index: 1 }),
        ),
        (20, 1, KERNEL_PAGE_SHIFTS, None),
        (24, 2, KERNEL_PAGE_SHIFTS, None),
        (0x110, 2, KERNEL_PAGE_SHIFTS, None),
        (0, 2, KERNEL_PAGE_SHIFTS, None),
    ];
    for (r7, count, shifts, pages) in cases {
        assert_eq!(
            invalidate_pages(r7, count, shifts),
            pages,
            "r7 {r7} count {count}"
        );
    }
}

#[test]
fn the_match_holds_the_low_16_high_bits_then_address_bits_0_to_40() {
    let cases = [
        (0, ADDRESS, false, 0x0000_0000_0012_3401),
        (0, ADDRESS | 0x80_0000, false, 0x0000_0000_0012_3481),
        (5, ADDRESS, true, 0x0005_0000_0012_3405),
        (0x1_0005, ADDRESS | 0x7F_FFFF, false, 0x0005_0000_0012_3401),
    ];
    for (high, address, large, expected) in cases {
        assert_eq!(
            invalidate_match(high, address, large),
            expected,
            "high {high:#x} address {address:#x} large {large}"
        );
    }
}

#[test]
fn the_primary_group_xors_the_segment_page_index_with_the_vsid() {
    // A 256 KB table has 2048 groups: an 11-bit group index.
    let cases = [
        (0, ADDRESS, 12, 18, (0x567 ^ 0x123) * 8),
        (1, ADDRESS, 12, 18, (0x567 ^ 0x123) * 8),
        (0, ADDRESS, 16, 18, (0x456 ^ 0x123) * 8),
        (0, ADDRESS, 20, 18, (0x45 ^ 0x123) * 8),
        (
            0,
            0x0000_0012_3000_0000 | (0x7FFF << 12),
            12,
            20,
            (0x1FFF ^ 0x123) * 8,
        ),
        (0, !0xFFF, 12, 18, 0),
    ];
    for (high, address, shift, exp, index) in cases {
        assert_eq!(
            invalidate_primary_group(high, address, shift, exp),
            index,
            "high {high} address {address:#x} shift {shift} exp {exp}"
        );
    }
}

#[test]
fn the_search_ignores_the_software_bits_57_to_60() {
    let software =
        doubleword_bit(57) | doubleword_bit(58) | doubleword_bit(59) | doubleword_bit(60);
    assert_eq!(INVALIDATE_IGNORED, software);
}

#[test]
fn a_large_entry_matches_the_size_index_of_its_lowest_clear_field_bit() {
    let mut cases = vec![
        (0, 0, true),
        (0x0010_0000, 0, true),
        (0x0010_0000, 1, false),
        (LARGE_PAGE_FIELD | 0x0010_0000, 7, false),
        (0x0010_0000 | PPE_PTE_LP, 0, false),
        (0x0010_0000 | PPE_PTE_LP, 1, true),
    ];
    cases.extend((0..8).map(|index| (LARGE_PAGE_FIELD, index, false)));
    for (word, index, matches) in cases {
        assert_eq!(
            invalidate_large_size(word, index),
            matches,
            "word {word:#x} index {index}"
        );
    }
}
