//! Public vocabulary for comparison results.

use crate::observation::{ObservedEvent, ObservedHashes, ObservedOutcome};

/// Which observable fields to compare.
///
/// Same-runner state hashes are compared under every mode; see
/// [`StateHashDivergence`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::VariantArray)]
pub enum CompareMode {
    /// Outcome + memory + full event sequence.
    Strict,
    /// Outcome + memory; events ignored.
    Memory,
    /// Outcome + events; memory ignored.
    Events,
    /// Outcome + events up to the shorter sequence length.
    Prefix,
}

/// Overall classification of a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::VariantArray)]
pub enum Classification {
    /// All compared fields agree.
    Match,
    /// One or more compared fields differ.
    Divergence,
    /// CellGov has no matching scenario for this test.
    Unsupported,
    /// Baselines disagree with each other; CellGov result is inconclusive.
    UnsettledOracle,
    /// The other compared fields agree, and the two sides hold state
    /// hashes of two schemes. The comparison skips the hashes and claims
    /// no divergence.
    SchemeMismatch,
}

impl Classification {
    /// Whether this classification produces a non-zero CLI exit code.
    pub fn exits_failure(&self) -> bool {
        match self {
            Classification::Divergence
            | Classification::UnsettledOracle
            | Classification::SchemeMismatch => true,
            Classification::Match | Classification::Unsupported => false,
        }
    }
}

/// First byte-level difference between two named memory regions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryDivergence {
    /// Region name from the manifest.
    pub region: String,
    /// Byte offset of the first differing byte.
    pub offset: usize,
    /// Byte in the expected observation, zero past that side's end.
    pub expected: u8,
    /// Byte in the actual observation, zero past that side's end.
    pub actual: u8,
    /// Expected and actual lengths when they differ, including when the surplus contains only zero bytes.
    pub lengths: Option<(usize, usize)>,
}

/// First difference between two event sequences.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDivergence {
    /// Index of the first differing event.
    pub index: usize,
    /// Event in the expected observation, if present.
    pub expected: Option<ObservedEvent>,
    /// Event in the actual observation, if present.
    pub actual: Option<ObservedEvent>,
}

/// Same-runner state hashes that disagree.
///
/// Both observations must supply hashes from the same runner and scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateHashDivergence {
    /// Hashes in the expected observation.
    pub expected: ObservedHashes,
    /// Hashes in the actual observation.
    pub actual: ObservedHashes,
}

/// Structured result of comparing two observations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompareResult {
    /// Overall classification.
    pub classification: Classification,
    /// Mode used.
    pub mode: CompareMode,
    /// Set when outcomes differ.
    pub outcome_mismatch: Option<(ObservedOutcome, ObservedOutcome)>,
    /// First memory divergence, if any.
    pub memory_divergence: Option<MemoryDivergence>,
    /// First event divergence, if any.
    pub event_divergence: Option<EventDivergence>,
    /// Same-runner state-hash mismatch; checked under every mode.
    pub state_hash_divergence: Option<StateHashDivergence>,
    /// The (expected, actual) scheme ids when the same-runner state
    /// hashes use two schemes; see [`Classification::SchemeMismatch`].
    pub scheme_mismatch: Option<(u64, u64)>,
}

/// Result of comparing CellGov against multiple baselines.
///
/// Each later baseline is compared with the first. A divergence or scheme
/// mismatch returns `UnsettledOracle` before comparing the CellGov observation.
/// Otherwise the CellGov observation is compared with the first baseline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiCompareResult {
    /// Overall classification.
    pub classification: Classification,
    /// Mode used for every sub-comparison.
    pub mode: CompareMode,
    /// First disagreement with the first baseline, if oracles did not settle.
    pub oracle_divergence: Option<CompareResult>,
    /// CellGov vs. first baseline, if oracles settled.
    pub cellgov_result: Option<CompareResult>,
}
