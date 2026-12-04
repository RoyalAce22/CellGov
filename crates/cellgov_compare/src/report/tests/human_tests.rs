//! Human-readable report rendering for each classification and divergence detail kind.

use super::*;
use crate::compare::{
    Classification, CompareMode, CompareResult, EventDivergence, MemoryDivergence,
    MultiCompareResult,
};
use crate::observation::{ObservedEvent, ObservedEventKind, ObservedOutcome};

/// A result with the given classification and mode and no divergence detail.
fn result(classification: Classification, mode: CompareMode) -> CompareResult {
    CompareResult {
        classification,
        mode,
        outcome_mismatch: None,
        memory_divergence: None,
        state_hash_divergence: None,
        scheme_mismatch: None,
        event_divergence: None,
    }
}

#[test]
fn human_match_report() {
    let result = result(Classification::Match, CompareMode::Memory);
    let text = format_human(&result);
    assert!(text.contains("MATCH"));
    assert!(text.contains("memory"));
    assert!(!text.contains("outcome:"));
}

#[test]
fn human_divergence_with_outcome() {
    let result = CompareResult {
        outcome_mismatch: Some((ObservedOutcome::Completed, ObservedOutcome::Fault)),
        ..result(Classification::Divergence, CompareMode::Strict)
    };
    let text = format_human(&result);
    assert!(text.contains("DIVERGENCE"));
    assert!(text.contains("Completed"));
    assert!(text.contains("Fault"));
}

#[test]
fn human_divergence_with_memory() {
    let result = CompareResult {
        memory_divergence: Some(MemoryDivergence {
            region: "result".into(),
            offset: 3,
            expected: 0xAA,
            actual: 0xBB,
            lengths: None,
        }),
        ..result(Classification::Divergence, CompareMode::Memory)
    };
    let text = format_human(&result);
    assert!(text.contains("region=\"result\""));
    assert!(text.contains("offset=3"));
    assert!(text.contains("0xaa"));
    assert!(text.contains("0xbb"));
}

/// A length disagreement is a divergence the byte pair alone cannot
/// express, so the line has to carry both lengths.
#[test]
fn human_memory_divergence_names_both_lengths_when_they_differ() {
    let result = CompareResult {
        memory_divergence: Some(MemoryDivergence {
            region: "data".into(),
            offset: 2,
            expected: 0,
            actual: 0,
            lengths: Some((2, 4)),
        }),
        ..result(Classification::Divergence, CompareMode::Memory)
    };
    let text = format_human(&result);
    assert!(text.contains("expected_len=2"), "got {text}");
    assert!(text.contains("actual_len=4"), "got {text}");
}

#[test]
fn human_divergence_with_events() {
    let result = CompareResult {
        event_divergence: Some(EventDivergence {
            index: 1,
            expected: Some(ObservedEvent {
                kind: ObservedEventKind::MailboxSend,
                unit: 0,
                sequence: 1,
            }),
            actual: Some(ObservedEvent {
                kind: ObservedEventKind::UnitBlock,
                unit: 2,
                sequence: 1,
            }),
        }),
        ..result(Classification::Divergence, CompareMode::Events)
    };
    let text = format_human(&result);
    assert!(text.contains("index=1"));
    assert!(text.contains("MailboxSend"));
    assert!(text.contains("UnitBlock"));
}

#[test]
fn human_event_divergence_with_missing_actual() {
    let result = CompareResult {
        event_divergence: Some(EventDivergence {
            index: 2,
            expected: Some(ObservedEvent {
                kind: ObservedEventKind::DmaComplete,
                unit: 0,
                sequence: 2,
            }),
            actual: None,
        }),
        ..result(Classification::Divergence, CompareMode::Strict)
    };
    let text = format_human(&result);
    assert!(text.contains("<missing>"));
}

#[test]
fn human_unsupported_report() {
    let result = result(Classification::Unsupported, CompareMode::Memory);
    let text = format_human(&result);
    assert!(text.contains("UNSUPPORTED"));
}

#[test]
fn human_unsettled_oracle_report() {
    let result = result(Classification::UnsettledOracle, CompareMode::Strict);
    let text = format_human(&result);
    assert!(text.contains("UNSETTLED_ORACLE"));
}

#[test]
fn multi_human_match() {
    let result = MultiCompareResult {
        classification: Classification::Match,
        mode: CompareMode::Memory,
        oracle_divergence: None,
        cellgov_result: Some(result(Classification::Match, CompareMode::Memory)),
    };
    let text = format_multi_human(&result, 2);
    assert!(text.contains("MATCH"));
    assert!(text.contains("baselines: 2"));
    assert!(text.contains("oracle: AGREE"));
}

#[test]
fn multi_human_unsettled() {
    let result = MultiCompareResult {
        classification: Classification::UnsettledOracle,
        mode: CompareMode::Strict,
        oracle_divergence: Some(CompareResult {
            outcome_mismatch: Some((ObservedOutcome::Completed, ObservedOutcome::Fault)),
            ..result(Classification::Divergence, CompareMode::Strict)
        }),
        cellgov_result: None,
    };
    let text = format_multi_human(&result, 2);
    assert!(text.contains("UNSETTLED_ORACLE"));
    assert!(text.contains("oracle: DISAGREE"));
    assert!(text.contains("Completed"));
    assert!(text.contains("Fault"));
}
