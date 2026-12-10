//! The MFC-unmapped spans and the first byte of a range that they hold.

use super::*;

#[test]
fn the_first_mfc_unmapped_byte_of_a_range_is_the_first_byte_a_span_holds() {
    let mut mem = GuestMemory::new(0x4000);
    mem.declare_mfc_unmapped(0x2000, 0x100);
    mem.declare_mfc_unmapped(0x1000, 0x100);
    mem.declare_mfc_unmapped(0x1100, 0x10);
    mem.declare_mfc_unmapped(0x3000, 0);
    assert_eq!(
        mem.mfc_unmapped_spans(),
        [(0x1000, 0x1110), (0x2000, 0x2100)]
    );
    // (start, length, first unmapped byte). Sorted by start.
    for (start, len, byte) in [
        (0xF80, 0x80, None),
        (0xF80, 0x100, Some(0x1000)),
        (0x1000, 0, None),
        (0x1080, 0x80, Some(0x1080)),
        (0x1110, 0xEF0, None),
        (0x1110, 0xEF1, Some(0x2000)),
        (0x2100, 0x80, None),
    ] {
        assert_eq!(
            mem.mfc_unmapped_byte(start, len),
            byte,
            "{len:#x} bytes at {start:#x}"
        );
    }
}
