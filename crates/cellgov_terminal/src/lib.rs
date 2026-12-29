//! Terminal capabilities and ASCII progress output for host tools.
//! A process can run one live [`progress::ProgressBar`], which owns stderr.
//! Instrumented code uses [`progress::ProgressSink`] and can pass `&()` to discard progress.

pub mod caps;
pub mod ending;
pub mod interrupt;
pub mod progress;
