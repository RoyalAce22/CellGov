//! An invalid `lbzu`, or a compare against a nonzero immediate, does not
//! fuse, and a fused `lbzu` and `cmpwi` disassembles as its halves.

use crate::instruction::{AsmText, FusedPair, PpuInstruction as I};
use crate::shadow::test_support::{build_from_words, cmpwi_raw, lbzu_raw};

/// [PPC-Book1 p:33 s:3.3.2] a load with update is invalid when RA = 0 or
/// RA = RT, so neither fuses and the lbzu refuses on its own path.
#[test]
fn an_invalid_lbzu_does_not_fuse() {
    for first in [lbzu_raw(4, 0, 1), lbzu_raw(4, 4, 1)] {
        let shadow = build_from_words(0, &[first, cmpwi_raw(0, 4, 0)]);
        assert!(
            matches!(shadow.get(0), Some(I::Lbzu { .. })),
            "{first:#010x}"
        );
    }
}

#[test]
fn a_compare_against_another_immediate_does_not_fuse() {
    let shadow = build_from_words(0, &[lbzu_raw(4, 5, 1), cmpwi_raw(0, 4, 1)]);
    assert!(matches!(shadow.get(0), Some(I::Lbzu { .. })));
}

fn text(insn: &I) -> String {
    AsmText {
        insn,
        addr: 0,
        symbols: None,
    }
    .to_string()
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
}

#[test]
fn a_fused_lbzu_cmpwi_disassembles_as_its_halves() {
    let pair = |bf| {
        I::Fused(FusedPair::LbzuCmpwi {
            rt: 4,
            ra: 5,
            offset: -1,
            bf,
            cmp_ra: 6,
        })
    };
    assert_eq!(text(&pair(0)), "lbzu r4, -1(r5); cmpwi r6, 0");
    assert_eq!(text(&pair(7)), "lbzu r4, -1(r5); cmpwi cr7, r6, 0");
}
