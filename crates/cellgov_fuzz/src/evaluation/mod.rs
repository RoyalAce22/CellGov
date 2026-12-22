//! Runs repeated trials at equal budgets and compares the distributions.
//! The caller supplies the clock, storage, and the host description.
//!
//! Facts: `testing.evaluation.trial_distribution`, `testing.evaluation.rank_comparison`.

mod comparison;
mod plan;
mod results;
mod statistics;
mod trial;

pub use comparison::{
    comparable, compare, Comparison, ComparisonError, ComparisonVerdict, MetricComparison,
    MetricVerdict, ResultsSide,
};
pub use plan::{EvaluationPlan, EvaluationPlanError, TrialBudget, MIN_TRIALS};
pub use results::{
    summarize, Direction, EvaluationEnvironment, EvaluationResults, EvaluationSummary, Metric,
    ResultsError, CRATE_VERSION, EVALUATION_SCHEMA_VERSION,
};
pub use statistics::{Distribution, Magnitude, Superiority};
pub use trial::{run_trial, run_trial_with, ReductionCost, TrialCounts, TrialOutcome, TrialRecord};

#[cfg(test)]
#[path = "../tests/evaluation_tests.rs"]
mod tests;
