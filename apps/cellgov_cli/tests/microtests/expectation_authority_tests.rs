//! The expectation table against the console's capture: every word the
//! table pins is the word the console emitted, except where the manifest
//! declares the word volatile.
//!
//! The payload check holds a boot to the table, and the capture check
//! holds a boot to the console, so a case with a known defect is held
//! to neither word by word: it only has to keep differing. This test
//! holds the table itself to the console, so a held case's pinned
//! words stay asserted.

use cellgov_compare::manifest;

use super::*;

fn console_words(case: &Case, capture: &std::path::Path) -> Vec<u32> {
    let payload = cellgov_micro_suite::frame_payload(&capture.join("cgov_frame.bin"));
    assert!(
        payload.len().is_multiple_of(4),
        "{}: console payload {} bytes is not a whole number of u32 words",
        case.name,
        payload.len()
    );
    payload
        .chunks_exact(4)
        .map(|c| u32::from_be_bytes(c.try_into().unwrap()))
        .collect()
}

/// The payload byte ranges the manifest declares volatile.
fn volatile_payload_ranges(m: &manifest::ConsoleManifest) -> Vec<std::ops::Range<u64>> {
    m.ps3
        .volatile
        .iter()
        .map(|range| {
            let region = m
                .observe
                .memory_regions
                .iter()
                .find(|r| r.name == range.region)
                .unwrap_or_else(|| panic!("volatile range names no region: {}", range.region));
            let start = region.payload_offset() + range.offset;
            start..start + range.size
        })
        .collect()
}

/// What is wrong with `case`'s table against the console's `words`.
fn table_problems(case: &Case, words: &[u32], volatile: &[std::ops::Range<u64>]) -> Vec<String> {
    if words.len() != case.fields.len() {
        return vec![format!(
            "the console payload is {} words, the table has {}",
            words.len(),
            case.fields.len()
        )];
    }
    let mut problems = Vec::new();
    for (index, (&word, &(field, expect))) in words.iter().zip(case.fields).enumerate() {
        let at = 4 * index as u64;
        if volatile.iter().any(|r| r.start < at + 4 && at < r.end) {
            continue;
        }
        match expect {
            Exact(want) if want != word => problems.push(format!(
                "{field}: the table pins 0x{want:08x}, the console emitted 0x{word:08x}"
            )),
            NonZero if word == 0 => problems.push(format!(
                "{field}: the table wants non-zero, the console emitted 0"
            )),
            _ => {}
        }
    }
    problems
}

#[test]
fn every_pinned_word_is_the_one_the_console_emitted() {
    let suite = cellgov_micro_suite::micro_suite!();
    let mut problems = Vec::new();
    let mut compared = 0;
    for case in booted_cases() {
        let Some(capture) = suite
            .reference_capture_dir(case.name)
            .unwrap_or_else(|e| panic!("{e}"))
        else {
            continue;
        };
        let m = manifest::load_console(&manifest_path(case.name)).expect("manifest");
        let words = console_words(case, &capture);
        for problem in table_problems(case, &words, &volatile_payload_ranges(&m)) {
            problems.push(format!("{}: {problem}", case.name));
        }
        compared += 1;
    }
    assert!(compared > 0, "no case has a console capture");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Anchors the comparison against a hand-built table, so a comparison
/// that reports nothing cannot pass the capture walk.
#[test]
fn a_pinned_word_the_console_did_not_emit_is_reported() {
    static CASE: Case = Case {
        name: "hand_built",
        max_steps: 1,
        fields: &[
            ("status", Exact(0)),
            ("wrong", Exact(7)),
            ("empty", NonZero),
            ("volatile_id", Exact(9)),
            ("free", cases::Any),
        ],
    };
    let console = [0, 8, 0, 5, 5];
    // The fourth word, bytes 12 to 16, is volatile; a range past the
    // payload changes nothing.
    let volatile = vec![12..16, 40..44];
    assert_eq!(
        table_problems(&CASE, &console, &volatile),
        vec![
            "wrong: the table pins 0x00000007, the console emitted 0x00000008".to_string(),
            "empty: the table wants non-zero, the console emitted 0".to_string(),
        ]
    );
    assert_eq!(table_problems(&CASE, &console[..4], &[]).len(), 1);
}
