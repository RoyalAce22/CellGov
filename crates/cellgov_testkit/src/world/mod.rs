//! Fake [`ExecutionUnit`] implementations the scenario fixtures compose
//! to probe the runtime without an architectural interpreter.
//!
//! [`ExecutionUnit`]: cellgov_exec::ExecutionUnit

mod basic;
mod dma;
mod mailbox;
mod signal;
mod step;
mod writers;

pub use basic::*;
pub use dma::*;
pub use mailbox::*;
pub use signal::*;
pub use writers::*;

#[cfg(test)]
#[path = "tests/world_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/sleeping_writer_tests.rs"]
mod sleeping_writer_tests;
