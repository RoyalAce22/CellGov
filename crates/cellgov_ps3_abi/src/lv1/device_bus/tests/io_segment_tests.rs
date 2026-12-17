use super::*;

/// [OFW-4.93 lv1 a:0x2D9D38-0x2D9E90] checks the address space, then the
/// size, then the page shift, each at 64 bits.
#[test]
fn each_check_gets_its_marked_status_in_lv1_order() {
    let cases = [
        ((0, 0x2_0000, 12), None),
        ((0, 1, 16), None),
        ((0, IO_SEGMENT_SIZE_MAX, 24), None),
        ((0, 0, 20), None),
        (
            (1, IO_SEGMENT_SIZE_MAX + 1, 13),
            Some(IO_SEGMENT_NO_SPACE_R3),
        ),
        ((1 << 32, 0x2_0000, 12), Some(IO_SEGMENT_NO_SPACE_R3)),
        ((0, IO_SEGMENT_SIZE_MAX + 1, 13), Some(IO_SEGMENT_SIZE_R3)),
        ((0, 1 << 35, 12), Some(IO_SEGMENT_SIZE_R3)),
        ((0, 0x2_0000, 13), Some(IO_SEGMENT_PAGE_SHIFT_R3)),
        ((0, 0x2_0000, 28), Some(IO_SEGMENT_PAGE_SHIFT_R3)),
        ((0, 0x2_0000, 12 | 1 << 32), Some(IO_SEGMENT_PAGE_SHIFT_R3)),
    ];
    assert_eq!(cases.len(), 11);
    for ((space, size, page_shift), r3) in cases {
        assert_eq!(
            io_segment_check_r3(space, size, page_shift),
            r3,
            "{space:#x} {size:#x} {page_shift:#x}"
        );
    }
}

#[test]
fn the_marked_statuses_hold_their_codes_and_segment_7_sits_at_0x7000_0000() {
    assert_eq!(IO_SEGMENT_NO_SPACE_R3, 0x0000_0001_FFFF_FFFA);
    assert_eq!(IO_SEGMENT_SIZE_R3, 0x0000_0002_FFFF_FFEF);
    assert_eq!(IO_SEGMENT_PAGE_SHIFT_R3, 0x0000_0004_FFFF_FFEF);
    assert_eq!(IO_SEGMENT_RELEASE_NO_ENTRY_R3, 0x0000_0002_FFFF_FFFA);
    assert_eq!(IO_SEGMENT_RELEASE_RANGE_R3, 0x0000_0002_FFFF_FFEF);
    assert_eq!(io_segment_address(IO_SEGMENT_INDEX_MAX), 0x7000_0000);
    assert_eq!(io_segment_index(0x7000_0000), IO_SEGMENT_INDEX_MAX);
}
