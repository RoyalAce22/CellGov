//! Runs one schedule and records every scheduling decision with the
//! full runnable set at each step.

use crate::decision::{DecisionLog, DecisionPoint};
use crate::dependency::StepFootprint;
use crate::util::{post_commit_stop, StopReason};
use cellgov_core::Runtime;

/// Record the scheduling decisions and stop reason of one run.
///
/// The log omits a committed step that ends the run with
/// [`StopReason::ChildInitUnserved`] or [`StopReason::StaleObservations`].
/// The memory hash covers that step.
/// A child initialization pass already pending at entry stops the run before any
/// step.
pub fn observe_decisions(rt: &mut Runtime) -> (DecisionLog, StopReason) {
    observe(rt, None)
}

/// [`observe_decisions`] that stops after `max_steps` committed steps
/// and reports [`StopReason::StepBound`].
pub fn observe_decisions_bounded(rt: &mut Runtime, max_steps: usize) -> (DecisionLog, StopReason) {
    observe(rt, Some(max_steps))
}

fn observe(rt: &mut Runtime, max_steps: Option<usize>) -> (DecisionLog, StopReason) {
    let mut log = DecisionLog::new();
    let mut committed = 0usize;
    let stop = loop {
        if rt.has_pending_child_init() {
            break StopReason::ChildInitUnserved;
        }
        let at_cap = max_steps.is_some_and(|cap| committed >= cap);
        if at_cap && rt.can_take_another_step() {
            break StopReason::StepBound;
        }
        let step_idx = rt.steps_taken();
        let mut step = match rt.step() {
            Ok(step) => step,
            Err(e) => break StopReason::from_step_error(e),
        };
        // A step past the cap means `Runtime::can_take_another_step` and
        // `Runtime::step` disagree.
        debug_assert!(
            !at_cap,
            "the cap was reached, the predicate saw no step left, and one ran",
        );
        // Use the scheduler's runnable set after any warp.
        let runnable: Vec<_> = step.runnable.clone();
        let mut footprint =
            StepFootprint::from_step(step.unit, step.result.yield_reason, &step.effects);
        if let Err(e) = rt.commit_step(&mut step) {
            break StopReason::CommitError(e);
        }
        if let Err(e) = footprint.note_commit(rt, &step, &runnable) {
            break StopReason::StaleObservations(e);
        }
        if let Some(stop) = post_commit_stop(rt, &step.result) {
            break stop;
        }
        log.push(DecisionPoint {
            step: step_idx,
            runnable,
            chosen: step.unit,
            footprint,
        });
        committed += 1;
    };
    (log, stop)
}

#[cfg(test)]
#[path = "tests/observer_tests.rs"]
mod tests;
