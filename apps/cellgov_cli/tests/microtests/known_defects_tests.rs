//! The shape of `KNOWN_DEFECTS`, and how the payload and capture checks
//! hold a case's listed words.

use super::hardware_match_tests::{capture_word_problems, unjudged_payload_ranges};
use super::*;

/// Each row names a case of the table, lists at least one word, and
/// lists each word once, inside the payload. The issues of a row are
/// sorted, so two fixes edit different lines. Each listed word is one a
/// check can see right: the table pins it, or the case has a capture
/// that judges it, because the word is not volatile and no identity
/// range covers it whole.
#[test]
fn every_known_defect_lists_words_of_its_payload() {
    let suite = cellgov_micro_suite::micro_suite!();
    let mut names: Vec<&str> = Vec::new();
    for defect in KNOWN_DEFECTS {
        let case = CASES
            .iter()
            .find(|case| case.name == defect.case)
            .unwrap_or_else(|| panic!("{}: no case of that name", defect.case));
        let unjudged = suite
            .reference_capture_dir(case.name)
            .unwrap_or_else(|e| panic!("{e}"))
            .map(|_| {
                let m = cellgov_compare::manifest::load_console(&manifest_path(case.name))
                    .expect("manifest");
                unjudged_payload_ranges(&m, case.fields.len())
            });
        assert!(!defect.words.is_empty(), "{}: no listed word", case.name);
        let issues: Vec<u32> = defect.words.iter().map(|(issue, _)| *issue).collect();
        assert!(
            issues.is_sorted_by(|a, b| a < b),
            "{}: the issues {issues:?} are not sorted and unique",
            case.name
        );
        let mut indices: Vec<usize> = Vec::new();
        for &(issue, words) in defect.words {
            assert!(!words.is_empty(), "{}: #{issue} lists no word", case.name);
            assert!(
                words.is_sorted_by(|a, b| a < b),
                "{}: #{issue}'s words {words:?} are not sorted and unique",
                case.name
            );
            indices.extend_from_slice(words);
        }
        for &index in &indices {
            assert!(
                index < case.fields.len(),
                "{}: word {index} is past the payload's {} words",
                case.name,
                case.fields.len()
            );
            assert!(index != 0, "{}: the status word is listed", case.name);
            let capture_judges = unjudged
                .as_ref()
                .is_some_and(|unjudged| !word_is_volatile(index, unjudged));
            assert!(
                table_pins(case, index) || capture_judges,
                "{}: word {index} ({}) is one neither check can see right, so its fix \
                 would go unseen",
                case.name,
                case.fields[index].0
            );
        }
        let listed = indices.len();
        indices.sort_unstable();
        indices.dedup();
        assert_eq!(
            indices.len(),
            listed,
            "{}: a word is listed twice",
            case.name
        );
        names.push(defect.case);
    }
    assert!(
        names.is_sorted(),
        "the rows are not sorted by case: {names:?}"
    );
}

/// A word the row does not list fails both checks, and so does a listed
/// word that a check can see right and finds right. A listed word that a
/// check cannot see right passes it: an `Any` or a `NonZero` word in the
/// payload check, a volatile word in the capture check.
#[test]
fn an_unlisted_wrong_word_and_a_right_listed_word_are_reported() {
    static CASE: Case = Case {
        name: "hand_built",
        max_steps: 1,
        fields: &[
            ("status", Exact(0)),
            ("listed_wrong", Exact(1)),
            ("listed_right", Exact(2)),
            ("unlisted_wrong", Exact(3)),
            ("listed_free", cases::Any),
            ("listed_volatile", Exact(5)),
            ("listed_nonzero", NonZero),
        ],
    };
    let listed: &[(u32, &[usize])] = &[(7, &[1, 2]), (9, &[4, 5, 6])];
    let booted = [0, 9, 2, 9, 9, 5, 9];
    let console = [0, 1, 2, 3, 4, 5, 6];
    let volatile = [20..24, 40..44];

    assert_eq!(
        payload_problems(&CASE, listed, &booted),
        vec![
            "word 3: unlisted_wrong: expected 0x00000003, got 0x00000009".to_string(),
            "word 2 (listed_right) is right, so #7 no longer reproduces there; \
             drop 2 from its KNOWN_DEFECTS entry"
                .to_string(),
            "word 5 (listed_volatile) is right, so #9 no longer reproduces there; \
             drop 5 from its KNOWN_DEFECTS entry"
                .to_string(),
        ]
    );

    // The volatile word is right in the booted payload too, and the
    // capture check does not judge it.
    assert_eq!(
        capture_word_problems(&CASE, listed, &booted, &console, &volatile),
        vec![
            "word 3: unlisted_wrong: the console emitted 0x00000003, CellGov 0x00000009"
                .to_string(),
            "word 2 (listed_right) is right, so #7 no longer reproduces there; \
             drop 2 from its KNOWN_DEFECTS entry"
                .to_string(),
        ]
    );

    let short = payload_problems(&CASE, listed, &booted[..5]);
    assert_eq!(short.len(), 1, "{short:?}");
    assert!(
        short[0].starts_with("payload is 5 words, table expects 7"),
        "{short:?}"
    );
    assert_eq!(
        capture_word_problems(&CASE, listed, &booted[..5], &console, &[]),
        vec!["payload is 5 words, the console's is 7".to_string()]
    );
}
