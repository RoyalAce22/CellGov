//! Step drivers for `boot run` (diagnostic) and `boot bench`
//! (throughput).
//!
//! Both loops share `verdict::classify_step_outcome` for verdict
//! precedence. [`step_loop_ends_at`] says where a [`step_loop`] run
//! stops, and [`RunAnomalies`] which counters make a finished run's
//! own result suspect.

mod anomalies;
mod bench;
mod block_reason;
mod ctx;
mod driver;
mod end;
mod ring;
mod timing;
mod verdict;
mod witnesses;

pub(crate) mod tty;

#[cfg(test)]
#[path = "tests/run_support.rs"]
pub(crate) mod run_support;

pub(crate) use block_reason::block_reason_label;

/// Steps a loop retires between two reports to its progress sink.
///
/// The render thread ticks at 10 Hz and a boot retires millions of
/// steps a second, so a batch this size is finer than a frame shows.
/// The loop then pays one predictable branch per step instead of an
/// atomic add.
pub const STEP_REPORT_BATCH: usize = 8192;

pub use anomalies::RunAnomalies;
pub use bench::bench_step_loop;
pub use ctx::StepLoopCtx;
pub use driver::{step_loop, step_loop_ends_at};
pub use end::RunEnd;
pub use ring::{PcRing, Ring};
pub use timing::{compute_untracked, pct, StepTiming};
pub use verdict::{rsx_checkpoint_addr, rsx_reserved_write};
pub(crate) use witnesses::{system_ipc_fields, system_ipc_keys};
pub use witnesses::{BenchWitnesses, FinalUnit};
