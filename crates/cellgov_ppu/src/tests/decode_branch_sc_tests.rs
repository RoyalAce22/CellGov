//! Branch, sc, and Rc-mandatory conditional-store decode gates.

use super::table::{assert_rows_decode, assert_rows_reject, DecodeRow, RejectRow};
use super::*;

fn decode_cases() -> Vec<DecodeRow> {
    vec![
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
        (
            "stwcx. r1, r2, r3",
            (31u32 << 26) | (1u32 << 21) | (2u32 << 16) | (3u32 << 11) | (150u32 << 1) | 1,
            PpuInstruction::Stwcx {
                rs: 1,
                ra: 2,
                rb: 3,
            },
        ),
        (
            "stdcx. r1, r2, r3",
            (31u32 << 26) | (1u32 << 21) | (2u32 << 16) | (3u32 << 11) | (214u32 << 1) | 1,
            PpuInstruction::Stdcx {
                rs: 1,
                ra: 2,
                rb: 3,
            },
        ),
        (
            "ba 0x100",
            (18u32 << 26) | 0x100 | 0b10,
            PpuInstruction::B {
                offset: 0x100,
                aa: true,
                link: false,
            },
        ),
        (
            "bla 0x200",
            (18u32 << 26) | 0x200 | 0b11,
            PpuInstruction::B {
                offset: 0x200,
                aa: true,
                link: true,
            },
        ),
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
        // [PPC-Book1 p:8 s:1.7.3 SC-Form] Bit 30 must be 1. With it clear, this primary-17 word is reserved and must be rejected before syscall dispatch.
        ("primary 17 with bit 30 clear", 17u32 << 26),
        // [PPC-Book2 p:25 s:3.3] stwcx. is always Rc-set in the mnemonic.
        (
            "stwcx r1, r2, r3 with Rc=0",
            (31u32 << 26) | (1u32 << 21) | (2u32 << 16) | (3u32 << 11) | (150u32 << 1),
        ),
        // [PPC-Book2 p:25 s:3.3] `stdcx.` has XO 214 and requires Rc=1; the Rc=0 form is reserved and must be rejected.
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
