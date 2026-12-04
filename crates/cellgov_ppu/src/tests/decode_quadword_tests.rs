//! `lq` and `stq`: privileged, with `lq` RT = RA illegal, and each
//! rendered with its operands.

use super::*;
use crate::instruction::AsmText;

fn text(raw: u32) -> String {
    let insn = decode(raw).unwrap_or_else(|e| panic!("0x{raw:08x}: {e}"));
    AsmText {
        insn: &insn,
        addr: 0,
        symbols: None,
    }
    .to_string()
    .split_whitespace()
    .collect::<Vec<_>>()
    .join(" ")
}

/// A quadword row: its name, its raw word, the variant, and its rendered text.
type QuadwordRow = (&'static str, u32, PpuInstruction, &'static str);

fn quadword_cases() -> Vec<QuadwordRow> {
    let lq = 0xE08A_0020;
    let lq_rt_eq_ra = 0xE084_FFF0;
    let stq = 0xF88A_000A;
    vec![
        (
            "lq is privileged",
            lq,
            PpuInstruction::PpePrivileged { raw: lq },
            "lq r4, 32(r10)",
        ),
        (
            "lq with RT equal to RA is illegal",
            lq_rt_eq_ra,
            PpuInstruction::PpeIllegal { raw: lq_rt_eq_ra },
            "lq r4, -16(r4)",
        ),
        (
            "stq is privileged",
            stq,
            PpuInstruction::PpePrivileged { raw: stq },
            "stq r4, 8(r10)",
        ),
    ]
}

#[test]
fn quadword_encodings_decode_and_render_with_their_operands() {
    let cases = quadword_cases();
    assert!(!cases.is_empty(), "the quadword table has no rows");
    let mut mismatches = Vec::new();
    for (name, raw, expected, expected_text) in &cases {
        let got = decode(*raw);
        if got != Ok(*expected) {
            mismatches.push(format!(
                "{name}: {raw:#010x}\n   left: {got:?}\n  right: Ok({expected:?})"
            ));
            continue;
        }
        let got_text = text(*raw);
        if got_text != *expected_text {
            mismatches.push(format!(
                "{name}: {raw:#010x}\n   left: {got_text:?}\n  right: {expected_text:?}"
            ));
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} of {} quadword rows mismatched:\n{}",
        mismatches.len(),
        cases.len(),
        mismatches.join("\n")
    );
}

#[test]
fn the_reserved_primary_62_extended_opcode_stays_unrecognized() {
    let raw = 0xF88A_0003;
    assert_eq!(
        decode(raw),
        Err(PpuDecodeError::EncodingNotRecognized { raw })
    );
}
