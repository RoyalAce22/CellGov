use super::function_descriptor::encode_ps3_packed_opd;

#[test]
fn encode_ps3_packed_opd_byte_patterns() {
    let cases: &[(&str, u32, u32, [u8; 8])] = &[
        (
            "entry and TOC",
            0xCAFE_BABE,
            0xDEAD_BEEF,
            [0xCA, 0xFE, 0xBA, 0xBE, 0xDE, 0xAD, 0xBE, 0xEF],
        ),
        (
            "zero TOC",
            0x0000_FF00,
            0,
            [0x00, 0x00, 0xFF, 0x00, 0x00, 0x00, 0x00, 0x00],
        ),
    ];
    for (case, entry, toc, expected) in cases {
        assert_eq!(
            encode_ps3_packed_opd(*entry, *toc),
            *expected,
            "{case}: entry {entry:#x}, toc {toc:#x}"
        );
    }
}
