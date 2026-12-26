use super::*;

#[test]
fn a_fat_holds_its_first_bytes_and_then_the_links_in_the_width_of_the_type() {
    // The first bytes of each type
    // [OFW-4.93 lv2_kernel a:0x80000000002E3C30-0x80000000002E3C3B].
    let rows: [(FatType, &[u16], &[u8]); 7] = [
        (FatType::Fat12, &[], &[0xF8, 0xFF, 0xFF]),
        // The kernel writes the entry of an even cluster to the low 12 bits of
        // its 2 bytes, and of an odd cluster to the high 12 bits
        // [OFW-4.93 lv2_kernel a:0x8000000000173670-0x80000000001736C0].
        (FatType::Fat12, &[0x123], &[0xF8, 0xFF, 0xFF, 0x23, 0x01]),
        (
            FatType::Fat12,
            &[0x123, 0x456],
            &[0xF8, 0xFF, 0xFF, 0x23, 0x61, 0x45],
        ),
        (
            FatType::Fat12,
            &[CHAIN_END, 4, CHAIN_END],
            &[0xF8, 0xFF, 0xFF, 0xFF, 0x4F, 0x00, 0xFF, 0x0F],
        ),
        (
            FatType::Fat12,
            &[0, CHAIN_END],
            &[0xF8, 0xFF, 0xFF, 0, 0xF0, 0xFF],
        ),
        (FatType::Fat16, &[], &[0xF8, 0xFF, 0xFF, 0xFF]),
        (
            FatType::Fat16,
            &[0x1234, CHAIN_END],
            &[0xF8, 0xFF, 0xFF, 0xFF, 0x34, 0x12, 0xFF, 0xFF],
        ),
    ];
    for (fat_type, links, table) in rows {
        assert_eq!(fat_type.table(links), table, "{fat_type:?} {links:x?}");
    }
}
