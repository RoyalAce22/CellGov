//! Shared helpers used by the exploration entry points.

use crate::classify::{BaselineRun, ExplorationResult, OutcomeClass, ScheduleRecord};
use cellgov_core::{CommitError, FirstInvariantBreak, Runtime, StepError};
use cellgov_effects::FaultKind;

/// Why [`run_to_stall`] returned.
///
/// [`StopReason::Stalled`] and [`StopReason::Deadlocked`] end a
/// maximal execution. Every other reason leaves a prefix of the
/// schedule, whose memory hash is no finished run's answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::EnumCount)]
pub enum StopReason {
    /// No unit was runnable: the workload finished.
    Stalled,
    /// A unit is parked and no wake source is left to wake it.
    ///
    /// A deadlock is a maximal execution. A replay that deadlocks when the baseline
    /// finishes is a divergence.
    Deadlocked,
    /// A child waits for a staged initialization pass.
    ///
    /// The pass parks and releases other units without effects that the search can
    /// record. The staging step contributes to the memory hash but has no decision
    /// point.
    ChildInitUnserved,
    /// The caller's cap prevented a step that the execution could still take.
    StepBound,
    /// `Runtime::step` refused.
    StepError(StepError),
    /// `Runtime::commit_step` refused, so the step's effects never
    /// reached guest state.
    CommitError(CommitError),
    /// The runtime's observations were of another step than the one
    /// committed, so the step's footprint is unknown.
    StaleObservations(crate::dependency::StaleObservations),
    /// A unit faulted and the commit discarded its batch.
    Faulted(FaultKind),
    /// The commit discarded a write to a region whose memory is not modeled.
    ReservedStore {
        /// The first refused byte.
        addr: u64,
        /// The label of the refusing region.
        region: &'static str,
    },
}

/// What a [`StopReason`] says about the run that reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::VariantArray, strum::IntoStaticStr)]
pub enum StopClass {
    /// The workload ran itself out.
    #[strum(serialize = "finished")]
    Finished,
    /// A cap the caller set stopped a run with work still to do.
    #[strum(serialize = "bound")]
    Bound,
    /// No unit can run and nothing can wake one.
    #[strum(serialize = "blocked")]
    Blocked,
    /// The model refused the step or its commit, or the search refused
    /// the records the model published for it.
    #[strum(serialize = "refusal")]
    Refusal,
    /// A unit yielded because its step could not complete.
    #[strum(serialize = "fault")]
    Fault,
    /// The search cannot account for part of the window, regardless of the caller's cap.
    #[strum(serialize = "unserved")]
    Unserved,
}

impl StopClass {
    /// The one-word label the human and JSON reports both print.
    pub fn label(self) -> &'static str {
        <&'static str>::from(&self)
    }
}

impl StopReason {
    /// True when the run stopped before its execution was maximal.
    pub fn is_truncated(self) -> bool {
        !matches!(self, StopReason::Stalled | StopReason::Deadlocked)
    }

    /// Which class this stop belongs to.
    pub fn class(self) -> StopClass {
        match self {
            Self::Stalled => StopClass::Finished,
            Self::Deadlocked => StopClass::Blocked,
            Self::StepBound | Self::StepError(StepError::MaxStepsExceeded) => StopClass::Bound,
            Self::StepError(StepError::NoRunnableUnit | StepError::AllBlocked) => {
                StopClass::Blocked
            }
            Self::StepError(
                StepError::TimeOverflow
                | StepError::SchedulerNotReinstalled
                | StepError::HypercallRefused
                | StepError::HostWriteUnsettled
                | StepError::SpuMfcRefused
                | StepError::GpuCommandRefused,
            )
            | Self::CommitError(_)
            | Self::ReservedStore { .. } => StopClass::Refusal,
            Self::StaleObservations(_) => StopClass::Refusal,
            Self::Faulted(_) => StopClass::Fault,
            Self::ChildInitUnserved => StopClass::Unserved,
        }
    }

    /// The stop a refused `Runtime::step` ends the run with.
    pub(crate) fn from_step_error(error: StepError) -> Self {
        match error {
            StepError::NoRunnableUnit => Self::Stalled,
            StepError::AllBlocked => Self::Deadlocked,
            e => Self::StepError(e),
        }
    }
}

/// Report a stop caused by a step that committed.
///
/// Check for commit refusal first. Read the fault after the commit discards the batch
/// and counts the step.
pub(crate) fn post_commit_stop(
    rt: &Runtime,
    result: &cellgov_exec::ExecutionStepResult,
) -> Option<StopReason> {
    if rt.has_pending_child_init() {
        return Some(StopReason::ChildInitUnserved);
    }
    let fault = result.fault?;
    let diag = &result.local_diagnostics;
    match (diag.data_access, diag.faulting_ea) {
        (
            Some(cellgov_exec::DataAccessFault {
                store: true,
                refused_by: Some(region),
            }),
            Some(addr),
        ) => Some(StopReason::ReservedStore { addr, region }),
        _ => Some(StopReason::Faulted(fault)),
    }
}

impl std::fmt::Display for StopReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stalled => f.write_str("stalled"),
            Self::Deadlocked => f.write_str("deadlocked: a unit is parked with no wake source"),
            Self::ChildInitUnserved => f.write_str(
                "the window spans a spawn whose staged init pass parks every other unit \
                 through no effect, which no footprint records",
            ),
            Self::StepBound => f.write_str("replay step bound reached"),
            Self::StepError(e) => write!(f, "step refused: {e}"),
            Self::CommitError(e) => write!(f, "commit refused: {e}"),
            Self::StaleObservations(e) => write!(f, "footprint refused: {e}"),
            Self::Faulted(kind) => write!(f, "unit faulted: {kind:?}"),
            Self::ReservedStore { addr, region } => {
                write!(
                    f,
                    "store refused: 0x{addr:016x} is in reserved region {region}"
                )
            }
        }
    }
}

/// A [`StopReason`] with the PC the stopping step yielded at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrivenStop {
    /// Why the drive stopped.
    pub reason: StopReason,
    /// The PC the stopping step yielded at; `None` when no step ran or
    /// the unit reported none.
    pub pc: Option<u64>,
}

impl DrivenStop {
    fn before_a_step(reason: StopReason) -> Self {
        Self { reason, pc: None }
    }
}

/// Take and commit one step of the default schedule.
fn take_step(rt: &mut Runtime) -> Result<Option<u64>, DrivenStop> {
    let mut step = rt
        .step()
        .map_err(|e| DrivenStop::before_a_step(StopReason::from_step_error(e)))?;
    let pc = step.result.local_diagnostics.pc;
    let stop = |reason| DrivenStop { reason, pc };
    if let Err(e) = rt.commit_step(&mut step) {
        return Err(stop(StopReason::CommitError(e)));
    }
    if let Some(reason) = post_commit_stop(rt, &step.result) {
        return Err(stop(reason));
    }
    Ok(pc)
}

/// Commit each step until the runtime reports a stop or the caller reaches the cap.
///
/// An empty runnable set can still permit a warp to the next DMA completion or timer
/// deadline.
pub fn run_to_stall(rt: &mut Runtime, max_steps: usize) -> StopReason {
    let mut steps = 0;
    loop {
        if rt.has_pending_child_init() {
            return StopReason::ChildInitUnserved;
        }
        let at_cap = steps >= max_steps;
        if at_cap && rt.can_take_another_step() {
            return StopReason::StepBound;
        }
        let before = rt.steps_taken();
        let taken = take_step(rt);
        // A step past the cap means the predicate and Runtime::step disagree.
        debug_assert!(
            !at_cap || rt.steps_taken() == before,
            "the cap was reached, the predicate saw no step left, and one ran",
        );
        if let Err(stop) = taken {
            return stop.reason;
        }
        steps += 1;
    }
}

/// Where [`open_window`] opens a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowStart {
    /// The first step two or more units are runnable at.
    FirstBranchingPoint,
    /// A `Runtime::step()` count.
    Step(usize),
    /// A guest PC, matched against the PC a step yields at; a PC inside
    /// a batch never matches.
    Pc(u64),
}

impl std::fmt::Display for WindowStart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FirstBranchingPoint => f.write_str("first branching point"),
            Self::Step(n) => write!(f, "step {n}"),
            Self::Pc(addr) => write!(f, "pc 0x{addr:x}"),
        }
    }
}

/// The run ended before the window's start condition held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the window never opened at {start}: the run stopped after {steps} step(s) -- {} ({})", stop.reason, stop.reason.class().label())]
pub struct WindowNeverOpened {
    /// The condition the drive was running to.
    pub start: WindowStart,
    /// Steps the run took before the step that stopped it. A stop that
    /// a step ran into leaves `Runtime::steps_taken` one past this.
    pub steps: usize,
    /// What stopped it.
    pub stop: DrivenStop,
}

/// Run the default schedule to the start of an exploration window.
///
/// Return the runtime step count at the window start. The next `step()` runs the first
/// step of the window.
///
/// # Errors
///
/// [`WindowNeverOpened`] when the run stops before the condition holds,
/// including a staged child-init pass pending before a step, which
/// [`run_to_stall`] refuses the same way. The window then covers
/// nothing.
pub fn open_window(rt: &mut Runtime, start: WindowStart) -> Result<usize, WindowNeverOpened> {
    loop {
        let steps = rt.steps_taken();
        let ended = |stop| WindowNeverOpened { start, steps, stop };
        if rt.has_pending_child_init() {
            return Err(ended(DrivenStop::before_a_step(
                StopReason::ChildInitUnserved,
            )));
        }
        match start {
            WindowStart::FirstBranchingPoint if rt.registry().runnable_ids().count() >= 2 => {
                return Ok(steps)
            }
            WindowStart::Step(n) if steps >= n => return Ok(steps),
            _ => {}
        }
        let pc = take_step(rt).map_err(ended)?;
        if let (WindowStart::Pc(target), Some(pc)) = (start, pc) {
            if pc == target {
                return Ok(rt.steps_taken());
            }
        }
    }
}

/// Schedule counts and outcomes for one search.
pub struct AlternateIteration {
    /// Per-schedule outcomes.
    pub schedules: Vec<ScheduleRecord>,
    /// True if the `max_schedules` bound was hit, or if any replay
    /// returned a truncating [`StopReason`].
    pub bounds_hit: bool,
    /// Whether a complete alternate differed from the baseline.
    pub found_divergence: bool,
    /// Starts the search dropped before they reached a record; see
    /// [`ExplorationResult::schedules_pruned`].
    pub schedules_pruned: usize,
    /// Alternates whose replay stopped on a truncating [`StopReason`].
    pub schedules_truncated: usize,
    /// Alternates whose replay stopped on a [`StopClass::Refusal`].
    pub schedules_refused: usize,
}

impl AlternateIteration {
    /// Invalidate divergence claims when the baseline stops before a maximal execution.
    pub fn mark_baseline_truncated(&mut self) {
        self.found_divergence = false;
        self.bounds_hit = true;
        self.schedules_truncated = self.schedules.len();
        for record in &mut self.schedules {
            record.truncated = true;
        }
    }
}

/// Classify the exploration from its baseline and alternate schedules.
///
/// A baseline with zero committed steps cannot establish schedule stability.
pub fn classify_iteration(
    iter: AlternateIteration,
    baseline: BaselineRun,
    total_branching_points: usize,
    first_invariant_break: Option<FirstInvariantBreak>,
) -> ExplorationResult {
    let outcome = if iter.found_divergence {
        OutcomeClass::ScheduleSensitive
    } else if iter.bounds_hit || baseline.steps == 0 {
        OutcomeClass::Inconclusive
    } else {
        OutcomeClass::ScheduleStable
    };
    ExplorationResult {
        baseline_hash: baseline.hash,
        baseline_steps: baseline.steps,
        baseline_stop: baseline.stop,
        schedules: iter.schedules,
        outcome,
        total_branching_points,
        // Searches that measure these values replace the defaults.
        classes_explored: None,
        reversals_dropped: 0,
        bounds_hit: iter.bounds_hit,
        schedules_pruned: iter.schedules_pruned,
        schedules_truncated: iter.schedules_truncated,
        schedules_refused: iter.schedules_refused,
        first_invariant_break,
        first_mfc_exception: None,
    }
}

#[cfg(test)]
#[path = "tests/util_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/open_window_tests.rs"]
mod open_window_tests;

#[cfg(test)]
#[path = "tests/post_commit_stop_tests.rs"]
mod post_commit_stop_tests;
