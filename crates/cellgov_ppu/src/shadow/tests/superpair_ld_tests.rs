//! Two `ld` loads that are not one base 8 bytes apart fuse as any `ld`
//! pair, and a fused `ld` pair disassembles as its halves.

use crate::instruction::{FusedPair, PpuInstruction as I};
use crate::shadow::test_support::{build_from_words, ld_raw};

#[test]
fn a_gap_an_overflow_or_another_base_fuses_as_any_ld_pair() {
    for (first, second) in [
        (ld_raw(3, 1, 0), ld_raw(4, 1, 16)),
        (ld_raw(3, 1, 32760), ld_raw(4, 1, -32768)),
        (ld_raw(3, 1, 0), ld_raw(4, 2, 8)),
        (ld_raw(3, 1, 8), ld_raw(4, 1, 0)),
    ] {
        let shadow = build_from_words(0, &[first, second]);
        assert!(
            matches!(shadow.get(0), Some(I::Fused(FusedPair::LdLdAny { .. }))),
            "{first:#010x} {second:#010x}"
        );
    }
}

#[test]
fn a_fused_ld_pair_disassembles_as_its_halves() {
    let pair = I::Fused(FusedPair::LdLd {
        rt1: 30,
        rt2: 31,
        ra: 1,
        offset1: -16,
    });
    let text = crate::instruction::AsmText {
        insn: &pair,
        addr: 0,
        symbols: None,
    }
    .to_string();
    assert_eq!(
        text.split_whitespace().collect::<Vec<_>>().join(" "),
        "ld r30, -16(r1); ld r31, -8(r1)"
    );
}
