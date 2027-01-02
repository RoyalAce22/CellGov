//! Tests build a [`ScenarioFixture`], call [`run`], and assert on the [`ScenarioResult`].
//! The `scratch` feature adds temporary directories for filesystem tests.
//!
//! # Test policy
//!
//! - Assert on structured trace records and state hashes.
//! - Gate each suite that needs local PS3 data on a Cargo feature.
//!   With the feature enabled, fail the test if a required fixture is missing.
//! - Make a feature that needs SCE-wrapped data imply `decrypt`.
//!
//! # Property tests
//!
//! - Put property tests in `<subject>_proptests.rs` under `src/tests/` or a subdirectory of it, and declare the module with `#[cfg(test)]` and `#[path]`.
//! - Use `proptest.workspace = true` under dev-dependencies.
//! - The per-commit gate uses the default 256 cases. Set `PROPTEST_CASES` for longer runs.
//! - Commit the counterexample in `proptest-regressions/` so later runs replay it first.
//! - Pin the minimized counterexample in the sibling `<subject>_tests.rs` file.

#![allow(
    clippy::unwrap_used,
    reason = "test scaffolding: every consumer is a test, so .unwrap() panics are the correct failure mode"
)]

pub mod assertions;
pub mod bibliography;
pub mod console_cases;
// The reader panics on a bad volume. Only tests enable the feature, so shipped code cannot call it.
#[cfg(feature = "scratch")]
pub mod fat;
pub mod fixtures;
pub mod golden;
pub mod param_sfo;
pub mod paths;
pub mod regenerate;
pub mod runner;
#[cfg(feature = "scratch")]
pub mod scratch;
#[cfg(feature = "scratch")]
pub mod store;
// The same rule as for `fat`.
#[cfg(feature = "scratch")]
pub mod ufs;
pub mod world;

pub use fixtures::ScenarioFixture;
pub use golden::{assert_golden_trace, assert_golden_trace_prefix};
pub use runner::{run, ScenarioOutcome, ScenarioResult};
