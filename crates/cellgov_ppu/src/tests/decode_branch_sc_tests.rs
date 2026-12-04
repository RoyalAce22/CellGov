//! Branch, sc, and Rc-mandatory conditional-store decode gates.

use super::table::{assert_rows_decode, assert_rows_reject, DecodeRow, RejectRow};
use super::*;

fn decode_cases() -> Vec<DecodeRow> {
    vec![
        // Primary opcode 17, LEV=0.
        ("sc", 0x4400_0002, PpuInstruction::Sc { lev: 0 }),
        // blr -> bclr 20,0,0
        (
            "blr",
            0x4E80_0020,
            PpuInstruction::Bclr {
                bo: 20,
                bi: 0,
                link: false,
            },
        ),
        (
            "bl +8",
            0x4800_0009,
            PpuInstruction::B {
                offset: 8,
                aa: false,
                link: true,
            },
        ),
        // Primary 31, RS=1, RA=2, RB=3, XO=150, Rc=1.
        (
            "stwcx. r1, r2, r3",
            (31u32 << 26) | (1u32 << 21) | (2u32 << 16) | (3u32 << 11) | (150u32 << 1) | 1,
            PpuInstruction::Stwcx {
                rs: 1,
                ra: 2,
                rb: 3,
            },
        ),
        // Primary 31, RS=1, RA=2, RB=3, XO=214, Rc=1.
        (
            "stdcx. r1, r2, r3",
            (31u32 << 26) | (1u32 << 21) | (2u32 << 16) | (3u32 << 11) | (214u32 << 1) | 1,
            PpuInstruction::Stdcx {
                rs: 1,
                ra: 2,
                rb: 3,
            },
        ),
        // Primary 18, AA=1, LK=0. Encoding:
        // (18 << 26) | (li & 0x03FFFFFC) | (AA << 1) | LK, li = 0x100.
        (
            "ba 0x100",
            (18u32 << 26) | 0x100 | 0b10,
            PpuInstruction::B {
                offset: 0x100,
                aa: true,
                link: false,
            },
        ),
        // Primary 18, AA=1, LK=1.
        (
            "bla 0x200",
            (18u32 << 26) | 0x200 | 0b11,
            PpuInstruction::B {
                offset: 0x200,
                aa: true,
                link: true,
            },
        ),
        // Primary 16, AA=1, LK=0. Encoding:
        // (16<<26) | (BO<<21) | (BI<<16) | (BD<<2) | (AA<<1) | LK.
        // BO=12 (branch if true), BI=2, BD=0x10 (byte offset 0x40).
        (
            "bca 12, 2, 0x40",
            (16u32 << 26) | (12u32 << 21) | (2u32 << 16) | (0x10u32 << 2) | 0b10,
            PpuInstruction::Bc {
                bo: 12,
                bi: 2,
                offset: 0x40,
                aa: true,
                link: false,
            },
        ),
    ]
}

fn reject_cases() -> Vec<RejectRow> {
    vec![
        // [PPC-Book1 p:8 s:1.7.3 SC-Form] bit 30 must be 1. A
        // primary-17 word with bit-30 clear is an illegal
        // / reserved form, and must reject before it can
        // route to syscall dispatch with junk lev.
        ("primary 17 with bit 30 clear", 17u32 << 26),
        // [PPC-Book2 p:25 s:3.3] stwcx. is always Rc-set in the mnemonic.
        // An encoding with XO=150 and Rc=0 is a reserved form; the
        // decoder must reject it with no Stwcx produced.
        (
            "stwcx r1, r2, r3 with Rc=0",
            (31u32 << 26) | (1u32 << 21) | (2u32 << 16) | (3u32 << 11) | (150u32 << 1),
        ),
        // [PPC-Book2 p:25 s:3.3] stdcx. always Rc-set; XO=214 with Rc=0
        // is reserved and must reject.
        (
            "stdcx r1, r2, r3 with Rc=0",
            (31u32 << 26) | (1u32 << 21) | (2u32 << 16) | (3u32 << 11) | (214u32 << 1),
        ),
    ]
}

#[test]
fn branch_and_sc_encodings_decode_to_named_variants() {
    assert_rows_decode(&decode_cases());
}

#[test]
fn reserved_sc_and_conditional_store_forms_reject_with_their_raw_word() {
    assert_rows_reject(&reject_cases());
}

/// [PPC-Book3 p:12 s:2.3.1] bits 0:5 of LEV are a reserved field, and
/// [PPC-Book1 p:3 s:1.5.2] the processor ignores a reserved field.
#[test]
fn sc_reads_lev_bit_26_alone_and_ignores_bit_31() {
    let mut decoded = 0;
    for lev in 0u32..=0x7F {
        for bit31 in [0u32, 1] {
            let raw: u32 = (17u32 << 26) | (lev << 5) | 2 | bit31;
            let insn = decode(raw).unwrap_or_else(|e| panic!("0x{raw:08x}: {e:?}"));
            assert_eq!(
                insn,
                PpuInstruction::Sc {
                    lev: (lev & 1) as u8
                },
                "0x{raw:08x}"
            );
            decoded += 1;
        }
    }
    assert_eq!(decoded, 256);
}
