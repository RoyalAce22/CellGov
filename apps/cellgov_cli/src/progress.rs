//! Defines CLI progress phases and task labels for the shared progress renderer.

use cellgov_terminal::progress::{Task, Unit};

pub(crate) use cellgov_terminal::progress::ProgressSink;

/// Indexes the phase labels of [`BENCH_TASK`] and [`RUN_TASK`].
/// Progress ends with the step loop, before the result report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum BootPhase {
    /// Reading the image, loading firmware, and running module_start.
    Loading = 0,
    /// The step loop; [`enter_step_loop`] sets its denominator.
    Stepping = 1,
}

impl BootPhase {
    /// The code a [`ProgressSink`] stores.
    pub(crate) const fn code(self) -> u8 {
        self as u8
    }
}

/// Starts the step phase with `finish_line` as its step total.
/// If the caller supplies no total, the sink reports only retired steps.
pub(crate) fn enter_step_loop(progress: &dyn ProgressSink, finish_line: Option<u64>) {
    if let Some(steps) = finish_line {
        progress.totals(0, steps);
    }
    progress.phase(BootPhase::Stepping.code());
}

/// Streams progress because the boot can write to stdout during loading and the step loop.
pub(crate) const BENCH_TASK: Task = Task {
    verb: "Booting",
    tag: "bench",
    phases: &["loading", "stepping"],
    measured: BootPhase::Stepping as u8,
    unit: Unit::Steps,
    items: "",
    streaming: true,
};

/// Streams progress alongside guest TTY and `--trace` output.
pub(crate) const RUN_TASK: Task = Task {
    verb: "Booting",
    tag: "boot",
    phases: &["loading", "stepping"],
    measured: BootPhase::Stepping as u8,
    unit: Unit::Steps,
    items: "",
    streaming: true,
};

/// A stage of the gating pair, indexing [`BENCH_PAIR_TASK`]'s labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum BenchPairPhase {
    /// Both measurements, each in its own subprocess.
    Measuring = 0,
    /// The determinism, anchor and wall-drift gates.
    Comparing = 1,
}

impl BenchPairPhase {
    /// The code a [`ProgressSink`] stores.
    pub(crate) const fn code(self) -> u8 {
        self as u8
    }
}

/// Counts completed subprocess runs. The caller prints each result as soon as the subprocess returns.
pub(crate) const BENCH_PAIR_TASK: Task = Task {
    verb: "Benchmarking",
    tag: "bench",
    phases: &["measuring", "comparing"],
    measured: BenchPairPhase::Measuring as u8,
    unit: Unit::Items,
    items: "",
    streaming: true,
};

/// Counts one item per declared cell. The caller prints each verdict when that cell finishes.
pub(crate) const RECORD_ANCHORS_TASK: Task = Task {
    verb: "Recording",
    tag: "anchors",
    phases: &["measuring"],
    measured: 0,
    unit: Unit::Items,
    items: "",
    streaming: true,
};

/// Counts each case index that the schedule considers.
/// The task owns the terminal because the loop defers stderr until progress ends.
pub(crate) const FUZZ_CAMPAIGN_TASK: Task = Task {
    verb: "Fuzzing",
    tag: "fuzz",
    phases: &["running"],
    measured: 0,
    unit: Unit::Cases,
    items: "",
    streaming: false,
};

#[cfg(test)]
#[path = "tests/progress_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/step_loop_entry_tests.rs"]
mod step_loop_entry_tests;
