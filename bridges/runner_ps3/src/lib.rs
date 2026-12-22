//! Runs packaged microtests on a PS3 and converts their results to observations.
//! Command-line front ends share the reporting interface in [`verbs`].

pub mod capture;
pub mod captured;
pub mod cli;
pub mod console;
pub mod deploy;
pub mod env;
pub mod error;
pub mod lease;
pub mod ledger;
pub mod load;
pub mod passive;
pub mod peek;
pub mod provenance;
pub mod queue;
pub mod run;
pub mod transcript;
pub mod transport;
pub mod verbs;

pub use error::{ExitCode, RunnerPs3Error};

#[cfg(test)]
#[path = "tests/memory_console.rs"]
mod memory_console;
