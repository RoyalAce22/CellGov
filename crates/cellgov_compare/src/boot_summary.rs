//! Boot summaries for the title matrix. `boot run --save-boot-summary` writes them.

use cellgov_mem::GuestAddr;
use cellgov_time::Budget;
use serde::{Deserialize, Serialize};

use crate::identity::{BootOverrides, FirmwareIdentity, GameIdentity, RunIdentity};
use crate::runner_cellgov::BootOutcome;
use crate::witness_parse::UnsupportedSyscallWitness;
use crate::witnesses::WitnessSet;
use std::collections::BTreeMap;

/// One cell's run-side summary, JSON-serialized under
/// `tests/fixtures/<id>/cellgov/anchors/` by convention.
///
/// Deserialization checks the requested checkpoint and outcome with [`BootSummary::validate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "BootSummaryShadow")]
pub struct BootSummary {
    /// Checkpoint the boot was asked to stop at.
    pub checkpoint: CheckpointKind,
    /// How the boot actually ended.
    pub outcome: BootOutcome,
    /// Steps retired before the boot ended (one step = `budget`
    /// guest instructions).
    pub steps: u64,
    /// Per-step instruction budget; `steps * budget` is the total
    /// guest instructions retired.
    pub budget: Budget,
    /// Count of host invariant breaks. Missing counts deserialize as zero.
    /// A nonzero count does not change the exit status.
    pub host_invariant_breaks: u64,
    /// Per-witness baseline for this title, keyed by the `BENCH_*`
    /// name the boot path emits. Empty until the title is recorded.
    #[serde(default, skip_serializing_if = "WitnessSet::is_empty")]
    pub witnesses: WitnessSet,
    /// Per-ordinal null-backend evidence collected by the bench run.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub unsupported_syscalls: BTreeMap<u64, UnsupportedSyscallWitness>,
    /// Run identity. Older summaries may have no identity.
    #[serde(flatten)]
    pub identity: RunIdentity,
}

impl BootSummary {
    /// Construct with validation. `host_invariant_breaks` defaults
    /// to 0; callers measuring breaks use [`Self::new_with_breaks`].
    ///
    /// # Errors
    ///
    /// See [`BootSummaryError`] for the rejected cases.
    pub fn new(
        checkpoint: CheckpointKind,
        outcome: BootOutcome,
        steps: u64,
        budget: Budget,
    ) -> Result<Self, BootSummaryError> {
        Self::new_with_breaks(checkpoint, outcome, steps, budget, 0)
    }

    /// Construct a validated summary with a separate diagnostic count.
    ///
    /// # Errors
    ///
    /// See [`BootSummaryError`] for the rejected cases.
    pub fn new_with_breaks(
        checkpoint: CheckpointKind,
        outcome: BootOutcome,
        steps: u64,
        budget: Budget,
        host_invariant_breaks: u64,
    ) -> Result<Self, BootSummaryError> {
        let s = Self {
            checkpoint,
            outcome,
            steps,
            budget,
            host_invariant_breaks,
            witnesses: WitnessSet::new(),
            unsupported_syscalls: BTreeMap::new(),
            identity: RunIdentity::default(),
        };
        s.validate()?;
        Ok(s)
    }

    /// Total instructions retired to checkpoint: `steps * budget`.
    ///
    /// # Panics
    ///
    /// Panics on `u64` overflow, which [`validate`](Self::validate)
    /// rejects up front for any summary built via [`new`](Self::new)
    /// or deserialized from JSON.
    pub fn insns(&self) -> u64 {
        self.steps
            .checked_mul(self.budget.raw())
            .expect("steps * budget overflowed u64 -- pathological boot length")
    }

    /// Run on every JSON deserialize via `#[serde(try_from = ...)]`.
    ///
    /// # Errors
    ///
    /// See [`BootSummaryError`] for the rejected cases.
    pub fn validate(&self) -> Result<(), BootSummaryError> {
        match &self.outcome {
            BootOutcome::ProcessExit
            | BootOutcome::Fault
            | BootOutcome::MaxSteps
            | BootOutcome::TimeOverflow => {}
            BootOutcome::RsxWriteCheckpoint => match self.checkpoint {
                CheckpointKind::FirstRsxWrite => {}
                CheckpointKind::ProcessExit | CheckpointKind::Pc { .. } => {
                    return Err(BootSummaryError::RsxWriteOutcomeWithoutRsxCheckpoint {
                        checkpoint: self.checkpoint,
                    });
                }
            },
            BootOutcome::PcReached(addr) => {
                let outcome = GuestAddr::new(*addr);
                match self.checkpoint {
                    CheckpointKind::Pc { addr: cp } => {
                        if cp != outcome {
                            return Err(BootSummaryError::PcAddressMismatch {
                                checkpoint: cp,
                                outcome,
                            });
                        }
                    }
                    CheckpointKind::ProcessExit | CheckpointKind::FirstRsxWrite => {
                        return Err(BootSummaryError::PcReachedWithoutPcCheckpoint {
                            checkpoint: self.checkpoint,
                            outcome,
                        });
                    }
                }
            }
        }
        if self.steps.checked_mul(self.budget.raw()).is_none() {
            return Err(BootSummaryError::InsnsOverflow {
                steps: self.steps,
                budget: self.budget,
            });
        }
        Ok(())
    }
}

/// Apply validation on load and reject unknown fixture fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BootSummaryShadow {
    checkpoint: CheckpointKind,
    outcome: BootOutcome,
    steps: u64,
    budget: Budget,
    #[serde(default)]
    host_invariant_breaks: u64,
    #[serde(default)]
    witnesses: WitnessSet,
    #[serde(default)]
    unsupported_syscalls: BTreeMap<u64, UnsupportedSyscallWitness>,
    #[serde(default)]
    firmware: Option<FirmwareIdentity>,
    #[serde(default)]
    game: Option<GameIdentity>,
    #[serde(default)]
    overrides: BootOverrides,
}

impl TryFrom<BootSummaryShadow> for BootSummary {
    type Error = BootSummaryError;

    fn try_from(s: BootSummaryShadow) -> Result<Self, Self::Error> {
        let mut summary = Self::new_with_breaks(
            s.checkpoint,
            s.outcome,
            s.steps,
            s.budget,
            s.host_invariant_breaks,
        )?;
        summary.witnesses = s.witnesses;
        summary.unsupported_syscalls = s.unsupported_syscalls;
        summary.identity = RunIdentity {
            firmware: s.firmware,
            game: s.game,
            overrides: s.overrides,
        };
        Ok(summary)
    }
}

/// Why [`BootSummary::validate`] rejected a candidate.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BootSummaryError {
    /// `BootOutcome::RsxWriteCheckpoint` only pairs with
    /// `CheckpointKind::FirstRsxWrite`.
    #[error("RsxWriteCheckpoint outcome requires FirstRsxWrite checkpoint, got {checkpoint:?}")]
    RsxWriteOutcomeWithoutRsxCheckpoint {
        /// Checkpoint that was actually requested.
        checkpoint: CheckpointKind,
    },
    /// `BootOutcome::PcReached` requires `CheckpointKind::Pc`.
    #[error("PcReached({outcome}) outcome requires Pc checkpoint, got {checkpoint:?}")]
    PcReachedWithoutPcCheckpoint {
        /// Checkpoint that was actually requested.
        checkpoint: CheckpointKind,
        /// PC the run reported having reached.
        outcome: GuestAddr,
    },
    /// `BootOutcome::PcReached(a)` and `CheckpointKind::Pc { addr: b }`
    /// must address-match.
    #[error("pc checkpoint addr {checkpoint} does not match PcReached addr {outcome}")]
    PcAddressMismatch {
        /// Address declared in the `CheckpointKind::Pc` checkpoint.
        checkpoint: GuestAddr,
        /// Address carried by the `BootOutcome::PcReached` outcome.
        outcome: GuestAddr,
    },
    /// `steps * budget` does not fit in `u64`.
    #[error("steps * budget overflowed u64: {steps} * {budget}")]
    InsnsOverflow {
        /// Step count that triggered the overflow.
        steps: u64,
        /// Per-step budget that triggered the overflow.
        budget: Budget,
    },
}

/// JSON form of a boot's stop condition. The variants mirror `CheckpointTrigger` of
/// `cellgov_boot` one for one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CheckpointKind {
    /// Stop when the guest issues `_sys_process_exit`.
    ProcessExit,
    /// Stop on the first PPU write into the RSX command region.
    FirstRsxWrite,
    /// Stop when a step retires with PC equal to `addr`.
    Pc {
        /// Guest address the boot is anchored at.
        addr: GuestAddr,
    },
}

impl CheckpointKind {
    /// PascalCase label for the title matrix.
    pub fn as_markdown_label(&self) -> String {
        match self {
            Self::ProcessExit => "ProcessExit".to_string(),
            Self::FirstRsxWrite => "FirstRsxWrite".to_string(),
            Self::Pc { addr } => format!("Pc={addr:#x}"),
        }
    }
}

#[cfg(test)]
#[path = "tests/boot_summary_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/boot_summary_identity_tests.rs"]
mod identity_tests;
