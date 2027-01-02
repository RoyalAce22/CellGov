//! Option values that several `dev fuzz` verbs take.

use clap::ValueEnum;

/// Input construction strategy supported by instruction and sequence engines.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum FuzzStrategy {
    /// Use interpreter-owned typed descriptors.
    Structured,
    /// Feed complete 32-bit words to the decoder.
    RawWords,
}

/// Whether to reduce retained findings.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum FuzzReduction {
    /// Preserve the original case only.
    None,
    /// Reduce each retained finding to a smaller same-fingerprint case.
    OnFinding,
}

/// How a reducer chooses among reproducing candidates.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum FuzzReductionPolicy {
    /// Accept the lowest-ordered reproducing candidate of each round.
    Deterministic,
    /// Accept the first reproducing candidate the driver reports.
    Greedy,
}

impl From<FuzzStrategy> for cellgov_fuzz::GenerationStrategy {
    fn from(strategy: FuzzStrategy) -> Self {
        match strategy {
            FuzzStrategy::Structured => Self::Structured,
            FuzzStrategy::RawWords => Self::RawWords,
        }
    }
}

impl From<FuzzReductionPolicy> for cellgov_fuzz::reduce::ReductionPolicy {
    fn from(policy: FuzzReductionPolicy) -> Self {
        match policy {
            FuzzReductionPolicy::Deterministic => Self::Deterministic,
            FuzzReductionPolicy::Greedy => Self::Greedy,
        }
    }
}
