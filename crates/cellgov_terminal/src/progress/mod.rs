//! Reports progress from a worker to a terminal renderer.
//! Pass a [`Task`] to [`ProgressBar::start`] and send updates to its [`ProgressSink`].

mod bar;
mod frame;
#[cfg(test)]
#[path = "tests/serial.rs"]
mod serial;
mod sink;
mod state;
mod task;

pub use bar::{copy_plain_lines, release_terminal, ProgressBar};
pub use sink::ProgressSink;
pub use state::ProgressState;
pub use task::{Task, Unit};
