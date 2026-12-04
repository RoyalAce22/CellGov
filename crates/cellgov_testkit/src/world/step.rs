//! The step result every fixture returns.

use cellgov_exec::{ExecutionStepResult, YieldReason};
use cellgov_time::Budget;

/// A step that yields for `reason` after it spends the whole `budget`,
/// with no diagnostics, fault or syscall.
pub(crate) fn step(reason: YieldReason, budget: Budget) -> ExecutionStepResult {
    ExecutionStepResult::spent(reason, budget)
}
