//! Boot adapter: converts a finished boot run into the shared
//! [`Observation`] schema.

use crate::identity::RunIdentity;
use crate::observation::{Observation, ObservationMetadata, ObservedOutcome};

use super::region::{extract_regions, RegionDescriptor, RegionExtractError};

/// Boot stop reason before normalization by [`observe_from_boot`].
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, thiserror::Error,
)]
pub enum BootOutcome {
    /// Title called `sys_process_exit`.
    #[error("ProcessExit")]
    ProcessExit,
    /// Explicit runtime or architectural fault.
    #[error("Fault")]
    Fault,
    /// Step budget exhausted before any other stop condition fired.
    #[error("MaxSteps")]
    MaxSteps,
    /// First PPU write into the RSX command region, a checkpoint for titles that keep running.
    #[error("RsxWriteCheckpoint")]
    RsxWriteCheckpoint,
    /// A step retired with its PC equal to a caller-supplied PC.
    #[error("PcReached(0x{0:x})")]
    PcReached(u64),
    /// The internal time counter overflowed.
    #[error("TimeOverflow")]
    TimeOverflow,
}

/// Why parsing a [`BootOutcome`] from its `Display` form failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BootOutcomeParseError {
    /// The token did not match any known variant name.
    #[error("unknown BootOutcome variant: {0:?}")]
    UnknownVariant(String),
    /// `PcReached(...)` payload is not `0x`-prefixed hex.
    #[error("malformed PcReached payload: {0:?} (expected `0x<hex>`)")]
    MalformedPcReached(String),
}

impl std::str::FromStr for BootOutcome {
    type Err = BootOutcomeParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "ProcessExit" => Ok(Self::ProcessExit),
            "Fault" => Ok(Self::Fault),
            "MaxSteps" => Ok(Self::MaxSteps),
            "RsxWriteCheckpoint" => Ok(Self::RsxWriteCheckpoint),
            "TimeOverflow" => Ok(Self::TimeOverflow),
            other => {
                let payload = other
                    .strip_prefix("PcReached(")
                    .and_then(|s| s.strip_suffix(')'))
                    .ok_or_else(|| BootOutcomeParseError::UnknownVariant(other.to_string()))?;
                let addr_hex = payload.strip_prefix("0x").ok_or_else(|| {
                    BootOutcomeParseError::MalformedPcReached(payload.to_string())
                })?;
                u64::from_str_radix(addr_hex, 16)
                    .map(Self::PcReached)
                    .map_err(|_| BootOutcomeParseError::MalformedPcReached(payload.to_string()))
            }
        }
    }
}

/// Build an `Observation` from a completed boot run.
///
/// The boot does not retain state hashes. Pass an empty `tty_log` slice if no TTY capture exists.
///
/// The observation uses `Completed` for a reached checkpoint and `Timeout` when the step budget
/// runs out or the internal time counter overflows.
///
/// # Errors
///
/// [`RegionExtractError`] when the extractor refuses one of `regions`.
pub fn observe_from_boot(
    final_spaces: &super::region::SpaceSnapshots,
    outcome: BootOutcome,
    steps_taken: usize,
    regions: &[RegionDescriptor],
    tty_log: &[u8],
    identity: RunIdentity,
) -> Result<Observation, RegionExtractError> {
    let observed_outcome = match outcome {
        BootOutcome::ProcessExit => ObservedOutcome::ProcessExit,
        BootOutcome::Fault => ObservedOutcome::Fault,
        BootOutcome::MaxSteps => ObservedOutcome::Timeout,
        BootOutcome::RsxWriteCheckpoint => ObservedOutcome::Completed,
        BootOutcome::PcReached(_) => ObservedOutcome::Completed,
        BootOutcome::TimeOverflow => ObservedOutcome::Timeout,
    };

    Ok(Observation {
        outcome: observed_outcome,
        memory_regions: extract_regions(final_spaces, regions)?,
        events: Vec::new(),
        state_hashes: None,
        metadata: ObservationMetadata {
            runner: "cellgov-boot".into(),
            steps: Some(steps_taken),
        },
        tty_log: tty_log.to_vec(),
        identity,
        runner_firmware: None,
    })
}

#[cfg(test)]
#[path = "tests/boot_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/boot_identity_tests.rs"]
mod identity_tests;
