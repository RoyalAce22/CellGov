//! Quickening rewrites generic encodings into specialized instruction variants.

use crate::instruction::PpuInstruction as I;
use crate::shadow::test_support::{
    build_from_words, cmpwi_raw, li_raw, or_raw, ori_raw, rldicl_raw, rldicr_raw, rlwinm_raw,
};

/// A word that quickens alone: its name, its raw word, and the variant at slot 0.
type QuickenRow = (&'static str, u32, I);

/// Single words, each with the variant the shadow holds for it.
fn quicken_cases() -> [QuickenRow; 21] {
    [
        (
            "addi r3, r0, 42 is li",
            li_raw(3, 42),
            I::Li { rt: 3, imm: 42 },
        ),
        (
            "addi r3, r5, 42 (RA != 0) stays addi",
            (14 << 26) | (3 << 21) | (5 << 16) | (42u16 as u32),
            I::Addi {
                rt: 3,
                ra: 5,
                imm: 42,
            },
        ),
        (
            "or r3, r4, r4 is mr",
            or_raw(4, 3, 4),
            I::Mr { ra: 3, rs: 4 },
        ),
        (
            "or r3, r4, r5 (RS != RB) stays or",
            or_raw(4, 3, 5),
            I::Or {
                ra: 3,
                rs: 4,
                rb: 5,
                rc: false,
            },
        ),
        // `or rN, rN, rN` is the CBE PPE thread-priority hint family
        // (cctpl/cctpm/cctph); an Mr would erase its side effect.
        (
            "or r1, r1, r1 (priority hint) stays or",
            or_raw(1, 1, 1),
            I::Or {
                ra: 1,
                rs: 1,
                rb: 1,
                rc: false,
            },
        ),
        // The Rc = 0 guard on the Mr arm keeps the CR0 write.
        (
            "or. r3, r4, r4 stays or with rc",
            or_raw(4, 3, 4) | 1,
            I::Or {
                ra: 3,
                rs: 4,
                rb: 4,
                rc: true,
            },
        ),
        (
            "rlwinm r3, r4, 8, 0, 23 is slwi 8",
            rlwinm_raw(4, 3, 8, 0, 23),
            I::Slwi { ra: 3, rs: 4, n: 8 },
        ),
        (
            "rlwinm r3, r4, 24, 8, 31 is srwi 8",
            rlwinm_raw(4, 3, 24, 8, 31),
            I::Srwi { ra: 3, rs: 4, n: 8 },
        ),
        (
            "rlwinm r3, r4, 0, 16, 31 is clrlwi 16",
            rlwinm_raw(4, 3, 0, 16, 31),
            I::Clrlwi {
                ra: 3,
                rs: 4,
                n: 16,
            },
        ),
        // A 32-bit zero-extend: the sh == 0 guard on the Slwi arm routes it
        // to the canonical Clrlwi { n: 0 }.
        (
            "rlwinm r3, r4, 0, 0, 31 (sh 0) is clrlwi 0",
            rlwinm_raw(4, 3, 0, 0, 31),
            I::Clrlwi { ra: 3, rs: 4, n: 0 },
        ),
        // Every quickening guard requires Rc = 0, so the CR0 update stays.
        (
            "rlwinm. r3, r4, 8, 0, 23 stays rlwinm with rc",
            rlwinm_raw(4, 3, 8, 0, 23) | 1,
            I::Rlwinm {
                ra: 3,
                rs: 4,
                sh: 8,
                mb: 0,
                me: 23,
                rc: true,
            },
        ),
        ("ori r0, r0, 0 is nop", ori_raw(0, 0, 0), I::Nop),
        // `ori r3, r3, 0` waits for r3; `Nop` waits for nothing.
        (
            "ori r3, r3, 0 stays ori",
            ori_raw(3, 3, 0),
            I::Ori {
                ra: 3,
                rs: 3,
                imm: 0,
            },
        ),
        (
            "ori r3, r5, 0 (another register) stays ori",
            ori_raw(5, 3, 0),
            I::Ori {
                ra: 3,
                rs: 5,
                imm: 0,
            },
        ),
        (
            "ori r5, r5, 1 (nonzero immediate) stays ori",
            ori_raw(5, 5, 1),
            I::Ori {
                ra: 5,
                rs: 5,
                imm: 1,
            },
        ),
        (
            "cmpwi cr0, r3, 0 is CmpwZero",
            cmpwi_raw(0, 3, 0),
            I::CmpwZero { bf: 0, ra: 3 },
        ),
        (
            "cmpwi cr0, r3, 42 (nonzero immediate) stays cmpwi",
            cmpwi_raw(0, 3, 42),
            I::Cmpwi {
                bf: 0,
                ra: 3,
                imm: 42,
            },
        ),
        (
            "rldicl r3, r4, 0, 32 is clrldi 32",
            rldicl_raw(4, 3, 0, 32),
            I::Clrldi {
                ra: 3,
                rs: 4,
                n: 32,
            },
        ),
        (
            "rldicr r3, r4, 8, 55 is sldi 8",
            rldicr_raw(4, 3, 8, 55),
            I::Sldi { ra: 3, rs: 4, n: 8 },
        ),
        (
            "rldicl r3, r4, 56, 8 is srdi 8",
            rldicl_raw(4, 3, 56, 8),
            I::Srdi { ra: 3, rs: 4, n: 8 },
        ),
        (
            "rldicl r3, r4, 10, 20 (sh != 0, mb != 64 - sh) stays rldicl",
            rldicl_raw(4, 3, 10, 20),
            I::Rldicl {
                ra: 3,
                rs: 4,
                sh: 10,
                mb: 20,
                rc: false,
            },
        ),
    ]
}

#[test]
fn every_quicken_case_holds_its_variant() {
    let rows = quicken_cases();
    let mismatches: Vec<String> = rows
        .iter()
        .filter_map(|(name, raw, expected)| {
            let got = build_from_words(0, &[*raw]).get(0);
            (got != Some(*expected)).then(|| {
                format!("{name}: {raw:#010x}\n   left: {got:?}\n  right: Some({expected:?})")
            })
        })
        .collect();
    assert!(
        mismatches.is_empty(),
        "{} of {} quicken rows mismatched:\n{}",
        mismatches.len(),
        rows.len(),
        mismatches.join("\n")
    );
}

#[test]
fn refresh_applies_quickening() {
    let mut shadow = build_from_words(0, &[li_raw(3, 10)]);
    assert_eq!(shadow.get(0), Some(I::Li { rt: 3, imm: 10 }));
    // Invalidate and refresh with a new li instruction
    shadow.invalidate_range(0, 4);
    assert!(shadow.get(0).is_none());
    let refreshed = shadow.refresh(0, li_raw(4, 99));
    assert_eq!(refreshed, Some(Some(I::Li { rt: 4, imm: 99 })));
    assert_eq!(shadow.get(0), Some(I::Li { rt: 4, imm: 99 }));
}

#[test]
fn refresh_applies_quickening_or_to_mr() {
    let mut shadow = build_from_words(0, &[li_raw(3, 1)]);
    shadow.invalidate_range(0, 4);
    // Refresh with `or r5, r6, r6` => should quicken to Mr
    let refreshed = shadow.refresh(0, or_raw(6, 5, 6));
    assert_eq!(refreshed, Some(Some(I::Mr { ra: 5, rs: 6 })));
}
