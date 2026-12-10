//! The expectation table against the console's capture: every word the
//! table pins is the word the console emitted, except where the manifest
//! declares the word volatile.
//!
//! The payload check holds a boot to the table, and the capture check
//! holds a boot to the console. Neither holds a known defect's listed
//! words, so this test holds the table itself to the console, and the
//! listed words' pinned values stay asserted.

use cellgov_compare::manifest;

use super::*;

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
        if word_is_volatile(index, volatile) {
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
