//! The exit code of each outcome of `boot run`, and its name in the boot log.

use super::*;

#[test]
fn a_run_failure_keeps_the_boot_run_context() {
    assert_eq!(boot_run_error(&"failure").to_string(), "boot run: failure");
}

#[test]
fn each_outcome_has_its_exit_code_and_its_name_in_the_log() {
    let rows = [
        (BootOutcome::ProcessExit, false, 0, "process exit"),
        (BootOutcome::ProcessExit, true, 13, "lost wake response"),
        (BootOutcome::RsxWriteCheckpoint, false, 0, "checkpoint"),
        (
            BootOutcome::RsxWriteCheckpoint,
            true,
            13,
            "lost wake response",
        ),
        (BootOutcome::PcReached(0x1_0000), false, 0, "checkpoint"),
        (
            BootOutcome::PcReached(0x1_0000),
            true,
            13,
            "lost wake response",
        ),
        (BootOutcome::Fault, false, 10, "guest fault"),
        (BootOutcome::Fault, true, 10, "guest fault"),
        (BootOutcome::MaxSteps, false, 11, "step cap"),
        (BootOutcome::MaxSteps, true, 11, "step cap"),
        (BootOutcome::TimeOverflow, false, 12, "guest time overflow"),
        (BootOutcome::TimeOverflow, true, 12, "guest time overflow"),
    ];
    for (outcome, had_critical_anomaly, code, name) in rows {
        let summary = game::RunSummary {
            outcome,
            steps: 1,
            had_critical_anomaly,
        };
        let found = classify_run_game_exit(&summary);
        assert_eq!(
            (found, outcome_text(&summary, found)),
            (code, name),
            "{outcome}, had_critical_anomaly {had_critical_anomaly}"
        );
    }
}
