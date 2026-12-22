//! Workload and window entry points for [`crate::optimal::explore_optimal`].

use crate::classify::ExplorationResult;
use crate::config::ExplorationConfig;
use crate::optimal::explore_optimal;
use cellgov_core::Runtime;

/// Run bounded schedule exploration on a workload.
///
/// Returns `None` if the baseline has no branching points. Use [`explore_window`] to
/// get a result in that case.
///
/// Pass an already advanced runtime as `move || rt` to explore from its current state.
pub fn explore<F>(make_runtime: F, config: &ExplorationConfig) -> Option<ExplorationResult>
where
    F: FnOnce() -> Runtime,
{
    let result = explore_window(make_runtime, config);
    (result.total_branching_points > 0).then_some(result)
}

/// Run [`explore`] and report the baseline even if there are no branching points.
///
/// With no branching point, the verdict is schedule-stable when the baseline is
/// maximal, it commits at least one step, and the search hits no bound. Otherwise the
/// verdict is inconclusive.
pub fn explore_window<F>(make_runtime: F, config: &ExplorationConfig) -> ExplorationResult
where
    F: FnOnce() -> Runtime,
{
    explore_optimal(make_runtime, config)
}

#[cfg(test)]
#[path = "tests/explorer_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/mfc_exception_tests.rs"]
mod mfc_exception_tests;
