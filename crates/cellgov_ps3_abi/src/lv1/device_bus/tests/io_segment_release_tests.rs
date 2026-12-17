use super::*;

/// [OFW-4.93 lv1 a:0x2D890C-0x2D897C] checks the address space, then the
/// range of the bus address, then the start of a segment, each at 64
/// bits.
#[test]
fn each_release_check_gets_its_marked_status_in_lv1_order() {
    let top = 1 << IO_ADDRESS_SPACE_SHIFT;
    let cases = [
        ((0, 0), None),
        ((0, 0x7000_0000), None),
        ((0, top - IO_SEGMENT_SIZE_MAX), None),
        ((1, top + 1), Some(IO_SEGMENT_NO_SPACE_R3)),
        ((1 << 32, 0), Some(IO_SEGMENT_NO_SPACE_R3)),
        ((0, top), Some(IO_SEGMENT_RELEASE_RANGE_R3)),
        ((0, top + 1), Some(IO_SEGMENT_RELEASE_RANGE_R3)),
        ((0, u64::MAX), Some(IO_SEGMENT_RELEASE_RANGE_R3)),
        ((0, 0x1000), Some(IO_SEGMENT_RELEASE_NO_ENTRY_R3)),
        ((0, 0x1000_0001), Some(IO_SEGMENT_RELEASE_NO_ENTRY_R3)),
        ((0, top - 1), Some(IO_SEGMENT_RELEASE_NO_ENTRY_R3)),
    ];
    assert_eq!(cases.len(), 11);
    for ((space, address), r3) in cases {
        assert_eq!(
            io_segment_release_check_r3(space, address),
            r3,
            "{space:#x} {address:#x}"
        );
    }
}
