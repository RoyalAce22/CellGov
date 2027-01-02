//! `cellgov diff compare`.

mod command;
mod manifest;
mod scenario;

pub(super) use command::{run, CompareArgs, EXAMPLES};

#[cfg(test)]
#[path = "tests/compare_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/compare_disagreement_tests.rs"]
mod disagreement_tests;
