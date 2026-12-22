//! Per-title counters and the rules for checking them against a boot.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Marks successful input resolution. A failure after this marker belongs to the boot.
pub const BOOT_STARTED_SENTINEL: &str = "BENCH_BOOT_INPUTS_RESOLVED:";

/// Marks a missing title directory or EBOOT. A decryption or parse failure omits this marker.
pub const TITLE_NOT_INSTALLED_SENTINEL: &str = "BENCH_TITLE_NOT_INSTALLED:";

/// How strictly a recorded witness is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WitnessClass {
    /// `observed == expected`. For values whose movement is always a
    /// finding: invariant-break counts, anchors.
    Exact,
    /// `observed >= expected`. For counters where more work is fine
    /// but losing coverage is a regression.
    AtLeast,
    /// `observed == 0`. The boot does not reach this path.
    Absent,
    /// Never fails. Recorded so the value shows up in the diff.
    Informational,
}

impl WitnessClass {
    /// Assign a default class. A recorded baseline can specify a different class.
    pub fn classify_on_record(name: &str, observed: u64) -> Self {
        if Self::is_exact_by_default(name) {
            Self::Exact
        } else if observed == 0 {
            Self::Absent
        } else {
            Self::AtLeast
        }
    }

    /// Identify witnesses that require an exact match by default, because a move in
    /// either direction is a finding.
    pub fn is_exact_by_default(name: &str) -> bool {
        matches!(
            name,
            "host_invariant_breaks"
                | "vrsave_written"
                | "unsupported_syscalls_distinct"
                | "uart_cids_distinct"
                | "uart_unknown_cids"
        )
    }

    /// Check one observation, returning why it failed.
    ///
    /// # Errors
    ///
    /// Returns [`WitnessMismatch`] when the observation violates the
    /// class.
    pub fn check(self, name: &str, expected: u64, observed: u64) -> Result<(), WitnessMismatch> {
        let ok = match self {
            Self::Exact => observed == expected,
            Self::AtLeast => observed >= expected,
            Self::Absent => observed == 0,
            Self::Informational => true,
        };
        if ok {
            return Ok(());
        }
        Err(WitnessMismatch {
            name: name.to_string(),
            class: self,
            expected,
            observed,
        })
    }
}

/// One recorded witness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Witness {
    /// Value measured when the baseline was recorded. Booleans are
    /// recorded as 0 or 1.
    pub value: u64,
    /// How strictly [`value`](Self::value) is held.
    pub class: WitnessClass,
}

/// A title's baseline keyed by the witness names from its `BENCH_*` output.
pub type WitnessSet = BTreeMap<String, Witness>;

/// A single witness that failed its class check.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("witness {name}: expected {class:?} {expected}, observed {observed}")]
pub struct WitnessMismatch {
    /// Witness name, e.g. `"ldarx"`.
    pub name: String,
    /// Class that rejected the observation.
    pub class: WitnessClass,
    /// Recorded baseline value.
    pub expected: u64,
    /// Value this run produced.
    pub observed: u64,
}

/// One way a baseline check can fail.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WitnessFailure {
    /// The observed value violated the recorded class.
    #[error(transparent)]
    Mismatch(WitnessMismatch),
    /// The boot did not emit the `BENCH_*` line for the recorded witness.
    #[error("witness {name}: its line {line} never appeared in the boot output; the emitter is gone or the boot died before it")]
    LineAbsent {
        /// Witness name.
        name: String,
        /// The `BENCH_*` prefix that should have carried it.
        line: &'static str,
    },
    /// The baseline records a witness this build's line table does not
    /// know.
    #[error("witness {name}: recorded in the baseline but unknown to this build; re-record or migrate the baseline")]
    UnknownWitness {
        /// Witness name.
        name: String,
    },
}

/// Compare observations against a baseline.
///
/// Return all failures. Call [`unrecorded`] for new witnesses.
/// A missing value counts as zero only if the boot emitted its line.
pub fn check_all(
    baseline: &WitnessSet,
    observed: &crate::witness_parse::ParsedWitnesses,
) -> Vec<WitnessFailure> {
    baseline
        .iter()
        .filter_map(|(name, w)| {
            let Some(line) = crate::witness_parse::line_of(name) else {
                return Some(WitnessFailure::UnknownWitness { name: name.clone() });
            };
            if !observed.seen_lines.contains(line) {
                return Some(WitnessFailure::LineAbsent {
                    name: name.clone(),
                    line,
                });
            }
            let seen = observed.values.get(name).copied().unwrap_or(0);
            w.class
                .check(name, w.value, seen)
                .err()
                .map(WitnessFailure::Mismatch)
        })
        .collect()
}

/// Report new witness names to record in the next baseline.
pub fn unrecorded(baseline: &WitnessSet, observed: &BTreeMap<String, u64>) -> Vec<String> {
    observed
        .keys()
        .filter(|name| !baseline.contains_key(*name))
        .cloned()
        .collect()
}

/// Preserve existing witness classes when re-recording a baseline.
/// Reclassify an `Absent` witness if the new run observes a nonzero value.
pub fn record(previous: Option<&WitnessSet>, observed: &BTreeMap<String, u64>) -> WitnessSet {
    observed
        .iter()
        .map(|(name, &value)| {
            let class = match previous.and_then(|p| p.get(name)) {
                Some(w) if w.class == WitnessClass::Absent && value != 0 => {
                    WitnessClass::classify_on_record(name, value)
                }
                Some(w) => w.class,
                None => WitnessClass::classify_on_record(name, value),
            };
            (name.clone(), Witness { value, class })
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/witnesses_tests.rs"]
mod tests;
