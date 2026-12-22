//! The ISA-free run harness that every PPU and SPU engine shares.

use crate::boundary::{call_harness, call_target};
use crate::error::{FuzzError, InvariantError};
use crate::report::{CheckIdentity, FuzzReport, FuzzRun, FuzzTarget};
use crate::{FuzzConfig, GenerationStrategy};

/// Runs one engine over a fresh report and classifies how it ended.
///
/// A panic outside a target boundary fails the run with the target's
/// campaign stage, and the run keeps the evidence of the partial report.
pub(crate) fn guarded_run(
    target: FuzzTarget,
    config: FuzzConfig,
    run: impl FnOnce(&mut FuzzReport) -> Result<(), FuzzError>,
) -> FuzzRun {
    let mut report = FuzzReport::new(
        target,
        config.seed,
        config.strategy,
        config.retention,
        config.max_findings as usize,
        config.sequence_words,
    );
    match call_harness(|| run(&mut report)) {
        Ok(Ok(())) if config.schedule.is_cancelled() && report.is_clean() => {
            FuzzRun::cancelled(report)
        }
        Ok(Ok(())) => FuzzRun::completed(report),
        Ok(Err(error)) => FuzzRun::failed(report, error),
        Err(_) => FuzzRun::failed(
            report,
            InvariantError::UnexpectedPanic {
                stage: target.campaign_stage(),
            },
        ),
    }
}

/// Loads descriptors for a structured campaign with at least one case.
///
/// - For other campaigns, returns `Some` with an empty list.
/// - If registry construction panics, records a target-panic finding at the decoder check and returns `None`. The caller then runs no cases.
///
/// # Errors
///
/// Returns an invariant error if the report cannot count the case or record the finding.
pub(crate) fn load_descriptors<D>(
    strategy: GenerationStrategy,
    first_case: Option<u64>,
    report: &mut FuzzReport,
    registry: fn() -> Vec<D>,
    decoder: CheckIdentity,
) -> Result<Option<Vec<D>>, InvariantError> {
    let (GenerationStrategy::Structured, Some(first)) = (strategy, first_case) else {
        return Ok(Some(Vec::new()));
    };
    match call_target(registry) {
        Ok(descriptors) => Ok(Some(descriptors)),
        Err(payload) => {
            report.considered()?;
            report.record_target_panic(decoder, None, Vec::new(), first, payload)?;
            Ok(None)
        }
    }
}

#[cfg(test)]
#[path = "tests/engine_tests.rs"]
mod tests;
