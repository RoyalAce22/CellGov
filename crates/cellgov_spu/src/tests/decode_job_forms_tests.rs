//! Decode of the forms a compiler-built job's crt0 and main use.
//!
//! Words with a register triple come from such a job's binary.

use super::*;

/// Assembly text, binary word, and decoded instruction.
const FORMS: &[(&str, u32, SpuInstruction)] = &[
    (
        "hbra (ro 25, target 0x1078)",
        0x1008_3c19,
        SpuInstruction::Hbra {
            ro: 25,
            target: 0x1078,
        },
    ),
    (
        "hbra (ro 153 = ROH 1 || ROL 25, target 0x1078)",
        0x1088_3c19,
        SpuInstruction::Hbra {
            ro: 153,
            target: 0x1078,
        },
    ),
    ("dsync", 0x0060_0000, SpuInstruction::Dsync),
    (
        "cwx $7, $4, $5",
        0x3ac1_4207,
        SpuInstruction::Cwx {
            rt: 7,
            ra: 4,
            rb: 5,
        },
    ),
    (
        "cbx $16, $9, $10",
        0x3a82_8490,
        SpuInstruction::Cbx {
            rt: 16,
            ra: 9,
            rb: 10,
        },
    ),
    (
        "chx $7, $4, $5",
        0x3aa1_4207,
        SpuInstruction::Chx {
            rt: 7,
            ra: 4,
            rb: 5,
        },
    ),
    (
        "cdx $7, $4, $5",
        0x3ae1_4207,
        SpuInstruction::Cdx {
            rt: 7,
            ra: 4,
            rb: 5,
        },
    ),
    (
        "chd $6, 8($1)",
        0x3ea2_0086,
        SpuInstruction::Chd {
            rt: 6,
            ra: 1,
            imm: 8,
        },
    ),
    (
        "cdd $6, 8($1)",
        0x3ee2_0086,
        SpuInstruction::Cdd {
            rt: 6,
            ra: 1,
            imm: 8,
        },
    ),
    (
        "rotqmbyi $4, $4 (I7 = 0x72)",
        0x3fbc_8204,
        SpuInstruction::Rotqmbyi {
            rt: 4,
            ra: 4,
            imm: 0x72,
        },
    ),
    (
        "brhz $2, +0x14",
        0x2200_0282,
        SpuInstruction::Brhz { rt: 2, offset: 5 },
    ),
    (
        "biz $78, $0",
        0x2500_004e,
        SpuInstruction::Biz {
            rt: 78,
            ra: 0,
            d: false,
            e: false,
        },
    ),
    (
        "binz $78, $0",
        0x2520_004e,
        SpuInstruction::Binz {
            rt: 78,
            ra: 0,
            d: false,
            e: false,
        },
    ),
    (
        "bihz $78, $0",
        0x2540_004e,
        SpuInstruction::Bihz {
            rt: 78,
            ra: 0,
            d: false,
            e: false,
        },
    ),
    (
        "bihnz $78, $0",
        0x2560_004e,
        SpuInstruction::Bihnz {
            rt: 78,
            ra: 0,
            d: false,
            e: false,
        },
    ),
    (
        "rchcnt $2, $ch29",
        0x01e0_0e82,
        SpuInstruction::Rchcnt { rt: 2, channel: 29 },
    ),
    (
        "gb $3, $5",
        0x3600_0283,
        SpuInstruction::Gb { rt: 3, ra: 5 },
    ),
    (
        "gbh $3, $5",
        0x3620_0283,
        SpuInstruction::Gbh { rt: 3, ra: 5 },
    ),
];

#[test]
fn decodes_every_binary_form() {
    assert_eq!(FORMS.len(), 18);
    for (asm, word, expected) in FORMS {
        let insn = decode(*word).unwrap_or_else(|e| panic!("{asm} {word:#010x}: {e:?}"));
        assert_eq!(&insn, expected, "{asm} {word:#010x}");
    }
}

#[test]
fn ceqbi_from_binary_keeps_the_low_eight_immediate_bits() {
    assert_eq!(
        decode(0x7e00_0102).unwrap(),
        SpuInstruction::Ceqbi {
            rt: 2,
            ra: 2,
            imm: 0
        }
    );
    // I10 = 0x3AB: only 0xAB survives.
    assert_eq!(
        decode(0x7e00_0000 | (0x3AB << 14) | (9 << 7) | 3).unwrap(),
        SpuInstruction::Ceqbi {
            rt: 3,
            ra: 9,
            imm: 0xAB
        }
    );
}
