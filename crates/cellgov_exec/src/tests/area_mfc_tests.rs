//! The word of `MFC_DAR` after a transfer of one line and of several lines.

use super::last_translated_address;

#[test]
fn mfc_dar_names_the_first_byte_that_a_transfer_moves_in_its_last_line() {
    // The effective address, the size, and the word.
    let rows = [
        (0x3000, 0x80, 0x3000),
        // The kernel's own proxy command moves 896 bytes.
        (0x3000, 0x380, 0x3300),
        (0x3010, 0x10, 0x3010),
        (0x3010, 0x70, 0x3010),
        (0x3010, 0x80, 0x3080),
        // The put of the capture `spu_mfc_put_crosses_rodata`.
        // Facts: `hw.mfc.translation.put_into_read_only_page_dar`.
        (0x1008_FF80, 0x100, 0x1009_0000),
        (u64::MAX - 0x7F, 0x80, u64::MAX - 0x7F),
    ];
    for (ea, len, word) in rows {
        assert_eq!(last_translated_address(ea, len), word, "{ea:#x} {len:#x}");
    }
}
