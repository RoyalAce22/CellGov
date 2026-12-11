//! Shared test scaffolding: world builders, scenario fixtures, the canonical
//! runner, assertion helpers, and golden-trace comparisons.
//!
//! Tests build a [`ScenarioFixture`], hand it to [`run`], and assert on the
//! returned [`ScenarioResult`]. No test drives a `Runtime` directly.
//!
//! The scratch directories come from `tempfile`, behind the default-off
//! `scratch` feature, so `tempfile` stays out of a binary that depends
//! on this crate at run time, such as `cellgov_cli`.
//!
//! # Test policy
//!
//! - Assertions run against structured trace records and state hashes,
//!   never against text logs.
//! - A suite that needs local PS3 data (a firmware image, an owned title
//!   dump, compiled microtest ELFs) sits behind a cargo feature. No
//!   environment variable selects it. With the feature off, the target is not
//!   built. With it on, a missing fixture is a hard error.
//! - Nothing skips silently, so `cargo test` on a fresh clone reports
//!   green only for the gates that ran.
//! - An external-data feature whose inputs are SCE-wrapped implies
//!   `decrypt`. The decrypt pipeline's own synthetic-fixture tests run
//!   with `cargo test -p cellgov_install --features decrypt`.
//!
//! # Property tests
//!
//! A property is a `proptest` test over generated input. The workspace
//! keeps one convention for them:
//!
//! - A property lives beside the unit tests of the module it covers, in
//!   `src/tests/<subject>_proptests.rs`. The module declares it as
//!   `#[cfg(test)] #[path = "tests/<subject>_proptests.rs"] mod proptests;`.
//! - The crate takes `proptest.workspace = true` as a dev-dependency.
//! - The default case count (256) runs in the per-commit gate. A soak
//!   run sets `PROPTEST_CASES=<n>` in the environment.
//! - A failed property writes its minimised counterexample under the
//!   crate's `proptest-regressions/` directory. Commit that file: it
//!   replays the counterexample first on every later run.
//! - Before the fix lands, pin the minimised counterexample as a named
//!   unit test in the sibling `<subject>_tests.rs` file. The property
//!   finds the defect; the unit test records it.

#![allow(
    clippy::unwrap_used,
    reason = "test scaffolding: every consumer is a test, so .unwrap() panics are the correct failure mode"
)]

pub mod assertions;
pub mod bibliography;
pub mod console_cases;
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
pub mod world;

pub use fixtures::ScenarioFixture;
pub use golden::{assert_golden_trace, assert_golden_trace_prefix};
pub use runner::{run, ScenarioOutcome, ScenarioResult};
