//! Compare observations and group contiguous differing bytes into [`ByteDivergence`] runs.

mod compare;
mod format;
mod types;

pub use compare::*;
pub use format::*;
pub use types::*;

#[cfg(test)]
#[path = "tests/observation_compare_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/observation_compare_identity_tests.rs"]
mod identity_tests;
