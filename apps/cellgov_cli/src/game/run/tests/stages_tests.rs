use cellgov_compare::BootOutcome;

use super::{outcome_level, state_trace_mismatch};
use crate::boot_log::Level;

#[test]
fn only_a_fault_and_a_time_overflow_end_a_boot_at_the_fatal_level() {
    let rows = [
        (BootOutcome::ProcessExit, Level::Info),
        (BootOutcome::Fault, Level::Fatal),
        (BootOutcome::MaxSteps, Level::Info),
        (BootOutcome::RsxWriteCheckpoint, Level::Info),
        (BootOutcome::PcReached(0x1_0000), Level::Info),
        (BootOutcome::TimeOverflow, Level::Fatal),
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
    let expected = "save-state-trace: capture_state_trace is off for run.trace";
    assert_eq!(refusal, expected);
}

#[test]
fn the_capture_without_a_state_trace_path_is_refused() {
    let refusal = state_trace_mismatch(None, true).expect("a named refusal");
    let expected = "save-state-trace: capture_state_trace is on with no path";
    assert_eq!(refusal, expected);
}
