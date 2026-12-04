//! SPU instruction decode from raw binary words.

use super::*;

/// Assembly text, binary word, and decoded instruction.
const FORMS: &[(&str, u32, SpuInstruction)] = &[
    ("stop 0", 0x0000_0000, SpuInstruction::Stop { signal: 0 }),
    (
        "il $3, 12288",
        0x4098_0003,
        SpuInstruction::Il { rt: 3, imm: 12288 },
    ),
    (
        "stqd $0, 16($1)",
        0x2400_4080,
        SpuInstruction::Stqd {
            rt: 0,
            ra: 1,
            imm: 1,
        },
    ),
    (
        "ai $1, $1, -32",
        0x1cf8_0081,
        SpuInstruction::Ai {
            rt: 1,
            ra: 1,
            imm: -32,
        },
    ),
    (
        "ilhu $16, 4919",
        0x4109_9b90,
        SpuInstruction::Ilhu { rt: 16, imm: 4919 },
    ),
    (
        "iohl $16, 47789",
        0x60dd_5690,
        SpuInstruction::Iohl { rt: 16, imm: 47789 },
    ),
    (
        "wrch $ch16, $9",
        0x21a0_0809,
        SpuInstruction::Wrch { channel: 16, rt: 9 },
    ),
    (
        "rdch $2, $ch24",
        0x01a0_0c02,
        SpuInstruction::Rdch { rt: 2, channel: 24 },
    ),
    (
        "ori $9, $3, 0",
        0x0400_0189,
        SpuInstruction::Ori {
            rt: 9,
            ra: 3,
            imm: 0,
        },
    ),
    (
        "bi $0",
        0x3500_0000,
        SpuInstruction::Bi {
            ra: 0,
            d: false,
            e: false,
        },
    ),
    (
        "brsl $0, 0x378 (from PC 0x10)",
        0x3300_6d00,
        SpuInstruction::Brsl { rt: 0, offset: 218 },
    ),
    ("nop $127", 0x4020_007f, SpuInstruction::Nop { rt: 127 }),
    ("lnop", 0x0020_0000, SpuInstruction::Lnop),
    (
        "shufb $11, $2, $8, $5",
        0xb162_0105,
        SpuInstruction::Shufb {
            rt: 11,
            ra: 2,
            rb: 8,
            rc: 5,
        },
    ),
    (
        "cwd $5, 0($3)",
        0x3ec0_0185,
        SpuInstruction::Cwd {
            rt: 5,
            ra: 3,
            imm: 0,
        },
    ),
];

#[test]
fn decodes_every_binary_form() {
    assert_eq!(FORMS.len(), 15);
    for (asm, word, expected) in FORMS {
        let insn = decode(*word).unwrap_or_else(|e| panic!("{asm} {word:#010x}: {e:?}"));
        assert_eq!(&insn, expected, "{asm} {word:#010x}");
    }
}
