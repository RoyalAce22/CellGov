//! The record of the end of a [`super::step_loop`] run.

use cellgov_compare::BootOutcome;
use cellgov_diag::{event, Event, Place};

/// How a run ended.
#[derive(Debug, Clone, PartialEq)]
pub struct RunEnd {
    /// The end as the harness's terminal state.
    pub outcome: BootOutcome,
    /// Where the run ended.
    pub at: Place,
    /// The loop's own account of the end. The name is the kind of the end.
    pub event: Event,
}

impl RunEnd {
    pub(super) fn new(name: &'static str, outcome: BootOutcome, at: Place, report: String) -> Self {
        let event = Event {
            name,
            ..event!("run_end", "outcome: {report}", report)
        };
        Self { outcome, at, event }
    }
}
