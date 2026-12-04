use super::*;
use crate::report::FindingKind;
use crate::{RetentionConfig, RunOutcome, TargetPanicPayload};

/// Each target, the decoder check it records a panic at, and the stage a
/// harness panic reports.
const TARGETS: [(FuzzTarget, CheckIdentity, &str); 4] = [
    (
        FuzzTarget::PpuInstruction,
        CheckIdentity::PpuDecoder,
        "PPU campaign",
    ),
    (
        FuzzTarget::PpuSequence,
        CheckIdentity::PpuDecoder,
        "PPU campaign",
    ),
    (
        FuzzTarget::SpuInstruction,
        CheckIdentity::SpuDecoder,
        "SPU campaign",
    ),
    (
        FuzzTarget::SpuSequence,
        CheckIdentity::SpuDecoder,
        "SPU campaign",
    ),
];

fn record_one_panic(report: &mut FuzzReport, decoder: CheckIdentity) -> Result<(), FuzzError> {
    report.considered()?;
    report.record_target_panic(decoder, None, vec![0], 0, TargetPanicPayload::NonString)?;
    Ok(())
}

#[test]
fn typed_failures_keep_partial_report_evidence() {
    for (target, _, _) in TARGETS {
        let run = guarded_run(target, FuzzConfig::default(), |report| {
            report.considered()?;
            Err(InvariantError::CounterOverflow {
                counter: "test counter",
            }
            .into())
        });

        assert!(
            matches!(
                run.outcome,
                RunOutcome::HarnessFailure(FuzzError::Invariant(InvariantError::CounterOverflow {
                    counter: "test counter",
                }))
            ),
            "{target:?}: {:?}",
            run.outcome
        );
        assert_eq!(run.report.cases, 1, "{target:?}");
    }
}

#[test]
fn unexpected_panics_report_the_target_campaign_stage_and_keep_evidence() {
    for (target, decoder, stage) in TARGETS {
        let run = guarded_run(target, FuzzConfig::default(), |report| {
            record_one_panic(report, decoder)?;
            panic!("test harness panic");
        });

        assert_eq!(
            run.outcome,
            RunOutcome::HarnessFailure(FuzzError::Invariant(InvariantError::UnexpectedPanic {
                stage
            })),
            "{target:?}"
        );
        assert_eq!(run.report.cases, 1, "{target:?}");
        assert_eq!(
            run.report.finding_counts.get(&FindingKind::TargetPanic),
            Some(&1),
            "{target:?}"
        );
        assert_eq!(run.report.findings.len(), 1, "{target:?}");
    }
}

#[test]
fn cancellation_does_not_hide_a_target_panic() {
    let config = FuzzConfig {
        schedule: crate::CampaignSchedule {
            cancellation: Some(crate::CancellationBoundary(1)),
            ..crate::CampaignSchedule::default()
        },
        ..FuzzConfig::default()
    };
    for (target, decoder, _) in TARGETS {
        let run = guarded_run(target, config, |report| record_one_panic(report, decoder));

        assert_eq!(run.outcome, RunOutcome::TargetPanic, "{target:?}");
        assert_eq!(run.report.cases, 1, "{target:?}");
        assert_eq!(run.report.findings.len(), 1, "{target:?}");
        assert_eq!(run.report.findings[0].replay.target, target);
    }
}

fn panicking_registry() -> Vec<u8> {
    panic!("registry build failed")
}

fn one_entry_registry() -> Vec<u8> {
    vec![7]
}

fn empty_report(target: FuzzTarget) -> FuzzReport {
    FuzzReport::new(
        target,
        7,
        GenerationStrategy::Structured,
        RetentionConfig::default(),
        4,
        1,
    )
}

#[test]
fn load_descriptors_reads_the_registry_only_for_a_structured_campaign_with_a_first_case() {
    let mut report = empty_report(FuzzTarget::PpuInstruction);
    let structured = load_descriptors(
        GenerationStrategy::Structured,
        Some(3),
        &mut report,
        one_entry_registry,
        CheckIdentity::PpuDecoder,
    );
    let raw = load_descriptors(
        GenerationStrategy::RawWords,
        Some(3),
        &mut report,
        panicking_registry,
        CheckIdentity::PpuDecoder,
    );
    let no_case = load_descriptors(
        GenerationStrategy::Structured,
        None,
        &mut report,
        panicking_registry,
        CheckIdentity::PpuDecoder,
    );

    assert_eq!(structured, Ok(Some(vec![7])));
    assert_eq!(raw, Ok(Some(Vec::new())));
    assert_eq!(no_case, Ok(Some(Vec::new())));
    assert!(report.is_clean());
    assert_eq!(report.cases, 0);
}

#[test]
fn a_panicking_registry_records_one_decoder_panic_for_the_first_case() {
    for (target, decoder, _) in TARGETS {
        let mut report = empty_report(target);

        let loaded = load_descriptors(
            GenerationStrategy::Structured,
            Some(5),
            &mut report,
            panicking_registry,
            decoder,
        );

        assert_eq!(loaded, Ok(None), "{target:?}");
        assert_eq!(report.cases, 1, "{target:?}");
        assert_eq!(report.findings.len(), 1, "{target:?}");
        let finding = &report.findings[0];
        assert_eq!(finding.kind, FindingKind::TargetPanic, "{target:?}");
        assert_eq!(finding.fingerprint.check, decoder, "{target:?}");
        assert_eq!(finding.replay.case_index, 5, "{target:?}");
        assert_eq!(
            finding.panic_payload,
            Some(TargetPanicPayload::StaticStr(
                "registry build failed".to_owned()
            )),
            "{target:?}"
        );
    }
}

#[test]
fn a_cancelled_campaign_with_no_findings_ends_cancelled_and_an_uncancelled_one_completes() {
    let cancelled = FuzzConfig {
        schedule: crate::CampaignSchedule {
            cases: crate::CaseRange { first: 0, count: 3 },
            cancellation: Some(crate::CancellationBoundary(1)),
            ..crate::CampaignSchedule::default()
        },
        ..FuzzConfig::default()
    };
    let uncancelled = FuzzConfig {
        schedule: crate::CampaignSchedule {
            cases: crate::CaseRange { first: 0, count: 3 },
            ..crate::CampaignSchedule::default()
        },
        ..FuzzConfig::default()
    };
    for (target, _, _) in TARGETS {
        let stopped = guarded_run(target, cancelled, |report| {
            report.considered()?;
            Ok(())
        });
        let finished = guarded_run(target, uncancelled, |report| {
            report.considered()?;
            Ok(())
        });

        assert_eq!(stopped.outcome, RunOutcome::Cancelled, "{target:?}");
        assert_eq!(stopped.report.cases, 1, "{target:?}");
        assert_eq!(finished.outcome, RunOutcome::NoEligibleCases, "{target:?}");
    }
}
