//! The verdict a run set reaches over all of its runs.

use cellgov_compare::bench::{AnchorVerdict, BenchBootResult, BenchGate};

use super::throughput::ThroughputVerdict;

/// Result of one [`bench_boot_runs`](super::bench_boot_runs) invocation.
#[derive(Debug, Clone)]
pub struct BenchRunsOutcome {
    /// Every measurement taken, in the order they ran.
    pub runs: Vec<BenchBootResult>,
    pub throughput: ThroughputVerdict,
    pub gate: BenchGate,
    /// The first run's anchor verdict. A determinism break takes precedence over anchor drift.
    pub anchor: AnchorVerdict,
    /// Every way the runs failed to reproduce each other, empty unless
    /// `gate` is [`BenchGate::DeterminismBreak`].
    pub determinism_failures: Vec<String>,
}
