//! Checks scenario traces against known sequences of structured records.

use cellgov_trace::{TraceReader, TraceRecord};

/// Decode `actual_bytes` and assert exact equality against `expected`.
///
/// # Panics
///
/// Panics with scenario name, divergent record index, and the two records
/// on mismatch.
pub fn assert_golden_trace(scenario: &str, actual_bytes: &[u8], expected: &[TraceRecord]) {
    let actual: Vec<TraceRecord> = TraceReader::new(actual_bytes)
        .map(|r| r.expect("golden trace decode failed"))
        .collect();

    if actual.len() != expected.len() {
        panic!(
            "golden trace mismatch for '{scenario}': \
             expected {exp} records, got {act}",
            exp = expected.len(),
            act = actual.len()
        );
    }

    for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
        assert_eq!(a, e, "golden trace mismatch for '{scenario}' at record {i}");
    }
}

/// Decodes the full trace and compares its first `expected_prefix.len()` records.
/// Subsequent records may vary if they decode successfully.
pub fn assert_golden_trace_prefix(
    scenario: &str,
    actual_bytes: &[u8],
    expected_prefix: &[TraceRecord],
) {
    let actual: Vec<TraceRecord> = TraceReader::new(actual_bytes)
        .map(|r| r.expect("golden trace decode failed"))
        .collect();

    if actual.len() < expected_prefix.len() {
        panic!(
            "golden trace prefix mismatch for '{scenario}': \
             expected at least {exp} records, got {act}",
            exp = expected_prefix.len(),
            act = actual.len()
        );
    }

    for (i, (a, e)) in actual.iter().zip(expected_prefix.iter()).enumerate() {
        assert_eq!(
            a, e,
            "golden trace prefix mismatch for '{scenario}' at record {i}"
        );
    }
}

#[cfg(test)]
#[path = "tests/golden_tests.rs"]
mod tests;
