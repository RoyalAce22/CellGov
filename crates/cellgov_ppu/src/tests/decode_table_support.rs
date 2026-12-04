//! Row checkers the decode table tests share.

use super::*;

/// A row that decodes: its assembly text, its raw word, and the variant.
pub(super) type DecodeRow = (&'static str, u32, PpuInstruction);

/// A row that the decoder rejects: its description and its raw word.
pub(super) type RejectRow = (&'static str, u32);

/// Decodes every row and fails with each mismatch, named by its row.
pub(super) fn assert_rows_decode(rows: &[DecodeRow]) {
    assert!(!rows.is_empty(), "the decode table has no rows");
    let mismatches: Vec<String> = rows
        .iter()
        .filter_map(|(name, raw, expected)| {
            let got = decode(*raw);
            (got != Ok(*expected)).then(|| {
                format!("{name}: {raw:#010x}\n   left: {got:?}\n  right: Ok({expected:?})")
            })
        })
        .collect();
    assert!(
        mismatches.is_empty(),
        "{} of {} decode rows mismatched:\n{}",
        mismatches.len(),
        rows.len(),
        mismatches.join("\n")
    );
}

/// Decodes every row and fails unless the decoder rejects each one with its own raw word.
pub(super) fn assert_rows_reject(rows: &[RejectRow]) {
    assert!(!rows.is_empty(), "the reject table has no rows");
    let mismatches: Vec<String> = rows
        .iter()
        .filter_map(|(name, raw)| {
            let got = decode(*raw);
            (got.map_err(|e| e.raw()) != Err(*raw)).then(|| {
                format!("{name}: {raw:#010x}\n   left: {got:?}\n  right: Err(raw {raw:#010x})")
            })
        })
        .collect();
    assert!(
        mismatches.is_empty(),
        "{} of {} reject rows mismatched:\n{}",
        mismatches.len(),
        rows.len(),
        mismatches.join("\n")
    );
}
