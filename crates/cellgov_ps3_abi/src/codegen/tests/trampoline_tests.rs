//! Byte-exact encodings for lis/ori/sc trampolines and blr.

use super::*;

#[test]
fn encode_li_sc_byte_patterns() {
    let cases: &[(&str, u16, [u8; 8])] = &[
        (
            "process exit: li r11, 22 (addi r11, 0, 22); sc 0",
            22,
            [0x39, 0x60, 0x00, 0x16, 0x44, 0x00, 0x00, 0x02],
        ),
        (
            "sign-safe boundary: li r11, 0x7FFF; sc 0",
            0x7FFF,
            [0x39, 0x60, 0x7F, 0xFF, 0x44, 0x00, 0x00, 0x02],
        ),
    ];
    for (case, value, expected) in cases {
        assert_eq!(encode_li_sc(*value), *expected, "{case}: value {value:#x}");
    }
}

#[test]
fn encode_lis_ori_sc_byte_patterns() {
    let cases: &[(&str, u32, [u8; 12])] = &[
        (
            "callback return: lis r11, 8 (hi = 8); ori r11, r11, 0 (lo = 0); sc 0",
            0x80000,
            [
                0x3D, 0x60, 0x00, 0x08, 0x61, 0x6B, 0x00, 0x00, 0x44, 0x00, 0x00, 0x02,
            ],
        ),
        (
            "HLE import: lis r11, 1 (hi = 1); ori r11, r11, 5 (lo = 5); sc 0",
            0x10005,
            [
                0x3D, 0x60, 0x00, 0x01, 0x61, 0x6B, 0x00, 0x05, 0x44, 0x00, 0x00, 0x02,
            ],
        ),
        (
            "low half only: lis r11, 0 (hi = 0); ori r11, r11, 0xFFFF (lo = 0xFFFF); sc 0",
            0xFFFF,
            [
                0x3D, 0x60, 0x00, 0x00, 0x61, 0x6B, 0xFF, 0xFF, 0x44, 0x00, 0x00, 0x02,
            ],
        ),
        (
            "high half only: lis r11, 0x1234 (hi = 0x1234); ori r11, r11, 0 (lo = 0); sc 0",
            0x1234_0000,
            [
                0x3D, 0x60, 0x12, 0x34, 0x61, 0x6B, 0x00, 0x00, 0x44, 0x00, 0x00, 0x02,
            ],
        ),
        (
            "sign-safe boundary: lis r11, 0x7FFF; ori r11, r11, 0xFFFF; sc 0",
            0x7FFF_FFFF,
            [
                0x3D, 0x60, 0x7F, 0xFF, 0x61, 0x6B, 0xFF, 0xFF, 0x44, 0x00, 0x00, 0x02,
            ],
        ),
    ];
    for (case, value, expected) in cases {
        assert_eq!(
            encode_lis_ori_sc(*value),
            *expected,
            "{case}: value {value:#x}"
        );
    }
}

#[test]
fn sc_byte_pattern_pins_mandatory_bit_30() {
    for syscall_num in [0u32, 1, 0x10000, 0x80000, 0x7FFF_FFFF] {
        let bytes = encode_lis_ori_sc(syscall_num);
        assert_eq!(bytes[8], 0x44, "sc opcode byte for {syscall_num:#x}");
        assert_eq!(bytes[9], 0x00, "sc reserved-zero byte for {syscall_num:#x}");
        assert_eq!(
            bytes[10], 0x00,
            "sc reserved-zero byte for {syscall_num:#x}"
        );
        assert_eq!(bytes[11], 0x02, "sc bit-30 byte for {syscall_num:#x}");
    }
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "would sign-extend")]
fn encode_lis_ori_sc_rejects_bit_31_set() {
    let _ = encode_lis_ori_sc(0x8000_0000);
}

#[test]
fn encode_blr_canonical_byte_pattern() {
    assert_eq!(encode_blr(), [0x4E, 0x80, 0x00, 0x20]);
}
