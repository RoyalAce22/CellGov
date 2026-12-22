//! How a test run terminated.

use serde::{Deserialize, Serialize};

/// How a test run terminated.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    thiserror::Error,
    strum::VariantArray,
)]
pub enum ObservedOutcome {
    /// The run reached the harness stop point.
    #[error("Completed")]
    Completed,
    /// The title called `sys_process_exit`. This includes exits triggered by a title-side fault path.
    #[error("ProcessExit")]
    ProcessExit,
    /// No runnable units, but pending events or blocked receivers remain.
    #[error("Stalled")]
    Stalled,
    /// Max steps exceeded (CellGov) or wall-clock timeout (RPCS3).
    #[error("Timeout")]
    Timeout,
    /// Explicit runtime or architectural fault.
    #[error("Fault")]
    Fault,
}

#[cfg(test)]
#[path = "tests/outcome_tests.rs"]
mod tests;
