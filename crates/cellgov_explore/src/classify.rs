//! Outcome classification types for an exploration run.

use crate::util::StopReason;
use cellgov_core::FirstInvariantBreak;
use cellgov_event::UnitId;

/// The committed memory and SPU local stores that determine a verdict.
///
/// [`cellgov_core::Runtime::observable_hash`] folds this state.
///
/// A verdict excludes the following state:
///
/// - Sync state such as mailboxes, reservations and mapping metadata.
/// - Each unit's registers, program counter and channels.
///
/// Named regions in [`crate::explore_with_regions`] provide a separate comparison
/// against an oracle.
pub const OBSERVABLE: &str =
    "committed memory of every address space and every SPU's local store at the end of the run";

/// The wire form of [`OBSERVABLE`] in the JSON report.
pub const OBSERVABLE_LABEL: &str = "committed-memory-and-local-store";

/// Verdict of a bounded exploration run, with respect to
/// [`OBSERVABLE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::VariantArray, strum::IntoStaticStr)]
pub enum OutcomeClass {
    /// Every explored schedule produced the same observable.
    ///
    /// A count in [`ExplorationResult::classes_explored`] extends this verdict to all
    /// schedules.
    #[strum(serialize = "schedule-stable")]
    ScheduleStable,
    /// At least two explored schedules produced a distinct observable.
    #[strum(serialize = "schedule-sensitive")]
    ScheduleSensitive,
    /// A bound stopped the search before it found or ruled out a
    /// divergence.
    #[strum(serialize = "inconclusive")]
    Inconclusive,
}

/// Result of the default-schedule run used as the baseline for every alternate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BaselineRun {
    /// Observable hash ([`OBSERVABLE`]) after the baseline ran.
    pub hash: u64,
    /// Steps the baseline committed; see
    /// [`ExplorationResult::baseline_steps`].
    pub steps: usize,
    /// Why the baseline stopped.
    pub stop: StopReason,
}

/// One explored alternate schedule and its observable hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleRecord {
    /// Step index of the branching point this alternate diverges at.
    pub branch_step: usize,
    /// Unit forced at the branch point.
    pub alternate_choice: UnitId,
    /// Final observable hash ([`OBSERVABLE`]) after the alternate ran.
    pub memory_hash: u64,
    /// Why this replay stopped, independently of any truncation of the baseline.
    pub stop: StopReason,
    /// Whether the replay or the baseline stopped before its execution was maximal.
    ///
    /// A truncated record's hash cannot establish schedule sensitivity.
    pub truncated: bool,
}

/// Aggregate result of a bounded exploration run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplorationResult {
    /// Observable hash ([`OBSERVABLE`]) from the default-schedule
    /// baseline run.
    pub baseline_hash: u64,
    /// Number of steps the baseline committed.
    ///
    /// A refused commit advances [`cellgov_core::Runtime::steps_taken`] but
    /// contributes no step to this count.
    pub baseline_steps: usize,
    /// Why the baseline stopped.
    pub baseline_stop: StopReason,
    /// Records from each non-pruned alternate schedule explored.
    pub schedules: Vec<ScheduleRecord>,
    /// Verdict derived from comparing all hashes.
    pub outcome: OutcomeClass,
    /// Total branching points observed in the baseline run.
    pub total_branching_points: usize,
    /// Number of equivalence classes the search covered.
    ///
    /// The search reports `None` in these cases:
    ///
    /// - It can run more than one execution per class.
    /// - It stops before it covers every class.
    /// - It drops a reversal.
    pub classes_explored: Option<usize>,
    /// Number of reversals that the search owed and could not deliver.
    ///
    /// A dropped reversal invalidates [`Self::classes_explored`]. The optimal search
    /// counts sequences per frame. The backtrack-set search counts races per prefix.
    pub reversals_dropped: usize,
    /// True if the `max_schedules` bound was hit, or if the baseline or
    /// any replay stopped before the workload finished.
    ///
    /// [`Self::outcome`] can be [`OutcomeClass::Inconclusive`] with this
    /// false, when the baseline committed no step at all.
    pub bounds_hit: bool,
    /// Number of schedule starts pruned without loss of coverage.
    pub schedules_pruned: usize,
    /// Alternates whose recorded hash covers only a prefix of their
    /// schedule, counting every record when the baseline itself
    /// stopped short.
    pub schedules_truncated: usize,
    /// Number of alternates that ended in a [`crate::util::StopClass::Refusal`].
    pub schedules_refused: usize,
    /// First host invariant break in exploration order.
    ///
    /// A restore rewinds the LV2 host's own record to the snapshot.
    pub first_invariant_break: Option<FirstInvariantBreak>,
    /// First MFC exception in exploration order.
    ///
    /// The diagnostic includes an invalid command still queued at the stop if a drain
    /// would raise it.
    pub first_mfc_exception: Option<String>,
}

impl ExplorationResult {
    /// Every stop the search recorded: the baseline's, then each
    /// alternate's in [`Self::schedules`] order.
    pub fn stops(&self) -> impl Iterator<Item = StopReason> + '_ {
        std::iter::once(self.baseline_stop).chain(self.schedules.iter().map(|s| s.stop))
    }
}

#[cfg(test)]
#[path = "tests/classify_tests.rs"]
mod tests;
