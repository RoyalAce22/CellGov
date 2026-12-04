//! Shared test bodies for the differential vector-set test files.

use super::super::{assert_case, run_vectors, InstructionCase};

/// Run `cases` as one batch; panic naming every failed label.
///
/// `label` names the vector set in the failure text, for example
/// `"byte-reverse vectors"`.
#[track_caller]
pub(super) fn check_vector_set(label: &str, cases: &[InstructionCase]) {
    assert!(!cases.is_empty(), "{label} must produce at least one case");
    let report = run_vectors(cases);
    if !report.is_clean() {
        let detail = report
            .failed
            .iter()
            .map(|(case_label, outcome)| format!("  '{case_label}': {outcome:?}"))
            .collect::<Vec<_>>()
            .join("\n");
        panic!(
            "{label}: {} failure(s) of {}:\n{detail}",
            report.failed.len(),
            report.total()
        );
    }
}

/// Run each case on its own through `assert_case`.
#[track_caller]
pub(super) fn check_each_case(cases: &[InstructionCase]) {
    assert!(
        !cases.is_empty(),
        "a vector set must produce at least one case"
    );
    for case in cases {
        assert_case(case);
    }
}

/// Assert that some case label starts with each of `prefixes`.
#[track_caller]
pub(super) fn check_covers_ops(cases: &[InstructionCase], prefixes: &[&str]) {
    let labels: Vec<&str> = cases.iter().map(|c| c.label.as_str()).collect();
    for prefix in prefixes {
        assert!(
            labels.iter().any(|l| l.starts_with(prefix)),
            "vectors missing any '{prefix}' case"
        );
    }
}
