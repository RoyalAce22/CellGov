use cellgov_compare::BootOutcome;

use super::{outcome_level, state_trace_mismatch};
use crate::boot_log::Level;

#[test]
fn only_a_boot_that_failed_has_an_outcome_at_the_error_level() {
    let rows = [
        (BootOutcome::ProcessExit, Level::Info),
        (BootOutcome::Fault, Level::Error),
        (BootOutcome::MaxSteps, Level::Info),
        (BootOutcome::RsxWriteCheckpoint, Level::Info),
        (BootOutcome::PcReached(0x1_0000), Level::Info),
        (BootOutcome::TimeOverflow, Level::Error),
    ];
    for (outcome, level) in rows {
        assert_eq!(outcome_level(outcome), level, "{outcome:?}");
    }
}

#[test]
fn a_state_trace_path_with_the_capture_on_agrees() {
    assert!(state_trace_mismatch(Some("run.trace"), true).is_none());
}

#[test]
fn no_state_trace_and_no_capture_agrees() {
    assert!(state_trace_mismatch(None, false).is_none());
}

#[test]
fn a_state_trace_path_without_the_capture_is_refused() {
    let refusal = state_trace_mismatch(Some("run.trace"), false).expect("a named refusal");
    assert!(refusal.contains("run.trace"), "{refusal}");
    assert!(refusal.contains("state hash"), "{refusal}");
}

#[test]
fn the_capture_without_a_state_trace_path_is_refused() {
    let refusal = state_trace_mismatch(None, true).expect("a named refusal");
    assert!(refusal.contains("no save-state-trace path"), "{refusal}");
    assert!(refusal.contains("determinism-check budget"), "{refusal}");
}
