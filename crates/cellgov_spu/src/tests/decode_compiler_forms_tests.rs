//! Decode of the forms a C compiler's startup code and runtime emit,
//! from words taken out of the micro-test SPU images.

use super::*;

/// Assembly text, binary word, and decoded instruction.
const FORMS: &[(&str, u32, SpuInstruction)] = &[
    (
        "stqr $6, 0xa80 (i16 = 672 words)",
        0x2381_5006,
        SpuInstruction::Stqr { rt: 6, imm: 672 },
    ),
    (
        "lqr $4, 0x14",
        0x3380_0284,
        SpuInstruction::Lqr { rt: 4, imm: 5 },
    ),
    (
        "brhnz $4, +0x50",
        0x2300_0a04,
        SpuInstruction::Brhnz { rt: 4, offset: 20 },
    ),
    (
        "bisl $0, $4",
        0x3520_0200,
        SpuInstruction::Bisl {
            rt: 0,
            ra: 4,
            d: false,
            e: false,
        },
    ),
    (
        "or $33, $32, $28",
        0x0827_1021,
        SpuInstruction::Or {
            rt: 33,
            ra: 32,
            rb: 28,
        },
    ),
    (
        "and $24, $22, $23",
        0x1825_cb18,
        SpuInstruction::And {
            rt: 24,
            ra: 22,
            rb: 23,
        },
    ),
    (
        "shl $28, $27, $19",
        0x0b64_cd9c,
        SpuInstruction::Shl {
            rt: 28,
            ra: 27,
            rb: 19,
        },
    ),
    (
        "rotmi $8, $7, -31 (I7 = 0x61)",
        0x0f38_4388,
        SpuInstruction::Rotmi {
            rt: 8,
            ra: 7,
            imm: 0x61,
        },
    ),
    (
        "rotmai $7, $6, -2 (I7 = 0x7E)",
        0x0f5f_8307,
        SpuInstruction::Rotmai {
            rt: 7,
            ra: 6,
            imm: 0x7E,
        },
    ),
    (
        "shli $82, $2, 2",
        0x0f60_8152,
        SpuInstruction::Shli {
            rt: 82,
            ra: 2,
            imm: 2,
        },
    ),
    (
        "rotqbyi $4, $2, 12",
        0x3f83_0104,
        SpuInstruction::Rotqbyi {
            rt: 4,
            ra: 2,
            imm: 12,
        },
    ),
    (
        "cgti $16, $19, 31",
        0x4c07_c990,
        SpuInstruction::Cgti {
            rt: 16,
            ra: 19,
            imm: 31,
        },
    ),
    (
        "xsbh $4, $2",
        0x56c0_0104,
        SpuInstruction::Xsbh { rt: 4, ra: 2 },
    ),
    (
        "clgt $13, $80, $10",
        0x5802_a80d,
        SpuInstruction::Clgt {
            rt: 13,
            ra: 80,
            rb: 10,
        },
    ),
    (
        "selb $1, $1, $3, $4",
        0x8020_c084,
        SpuInstruction::Selb {
            rt: 1,
            ra: 1,
            rb: 3,
            rc: 4,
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

#[test]
fn lqr_negative_offset_sign_extends() {
    // i16 = 0xFFFC (-4)
    let insn = decode((0x067 << 23) | (0xFFFC << 7) | 9).unwrap();
    assert_eq!(insn, SpuInstruction::Lqr { rt: 9, imm: -4 });
}

#[test]
fn bisl_carries_its_interrupt_bits() {
    // [SPU-ISA p:181 s:7 Bisl] D is bit 12 and E is bit 13 (big-endian);
    // bit 11 is reserved. The test sets each bit on its own because the
    // D = E = 1 combination is reserved.
    let d_bit = 1 << (31 - 12);
    let e_bit = 1 << (31 - 13);
    let with_d = decode(0x3520_0200 | d_bit).unwrap();
    assert_eq!(
        with_d,
        SpuInstruction::Bisl {
            rt: 0,
            ra: 4,
            d: true,
            e: false
        }
    );
    let with_e = decode(0x3520_0200 | e_bit).unwrap();
    assert_eq!(
        with_e,
        SpuInstruction::Bisl {
            rt: 0,
            ra: 4,
            d: false,
            e: true
        }
    );
}

#[test]
fn rotqbyi_is_distinct_from_shlqbyi() {
    // Same fields, opcode 0x1FF -> shlqbyi, so the two never cross.
    let insn = decode(0x3fe3_0104).unwrap();
    assert_eq!(
        insn,
        SpuInstruction::Shlqbyi {
            rt: 4,
            ra: 2,
            imm: 12
        }
    );
}

#[test]
fn cgti_negative_immediate_sign_extends() {
    // cgti $3, $81, -1 -> 0x4cffe883
    let insn = decode(0x4cff_e883).unwrap();
    assert_eq!(
        insn,
        SpuInstruction::Cgti {
            rt: 3,
            ra: 81,
            imm: -1
        }
    );
}
