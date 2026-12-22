//! Append-only history of changes to a title's boot baseline.
//!
//! `dev record-anchors` appends one JSON object to `boot_history.jsonl`
//! when the steps, outcome, witness values, or run identity change.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::identity::RunIdentity;

const IDENTITY_FIELD: &str = "identity";

/// One recorded move.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootHistoryEntry {
    /// Steps retired at the checkpoint.
    pub steps: u64,
    /// Terminal outcome, as `BootOutcome`'s debug spelling.
    pub outcome: String,
    /// Every witness value measured on this run.
    pub witnesses: BTreeMap<String, u64>,
    /// Sorted, nonempty list of fields that changed.
    pub changed: Vec<String>,
    /// Run identity. Older entries may have no identity.
    #[serde(flatten)]
    pub identity: RunIdentity,
}

impl BootHistoryEntry {
    /// Build an entry for changes against the last history entry.
    /// Return `None` when the steps, outcome, witnesses, and identity agree.
    ///
    /// With no `previous` entry, record every measured field.
    /// A changed identity counts even if the measurements agree.
    pub fn new_if_changed(
        previous: Option<&Self>,
        steps: u64,
        outcome: &str,
        witnesses: BTreeMap<String, u64>,
        identity: RunIdentity,
    ) -> Option<Self> {
        let changed = match previous {
            None => {
                let mut names = vec!["steps".to_string(), "outcome".to_string()];
                names.extend(witnesses.keys().cloned());
                if let Some(name) = identity_move(&RunIdentity::default(), &identity) {
                    names.push(name);
                }
                names.sort();
                names
            }
            Some(prev) => {
                let mut names = Vec::new();
                if prev.steps != steps {
                    names.push("steps".to_string());
                }
                if prev.outcome != outcome {
                    names.push("outcome".to_string());
                }
                for (name, value) in &witnesses {
                    if prev.witnesses.get(name) != Some(value) {
                        names.push(name.clone());
                    }
                }
                for name in prev.witnesses.keys() {
                    if !witnesses.contains_key(name) {
                        names.push(format!("{name} (no longer emitted)"));
                    }
                }
                if let Some(name) = identity_move(&prev.identity, &identity) {
                    names.push(name);
                }
                names.sort();
                names
            }
        };
        if changed.is_empty() {
            return None;
        }
        Some(Self {
            steps,
            outcome: outcome.to_string(),
            witnesses,
            changed,
            identity,
        })
    }
}

/// A first known identity counts as a change so it enters the history.
fn identity_move(previous: &RunIdentity, current: &RunIdentity) -> Option<String> {
    match (previous.is_empty(), current.is_empty()) {
        (true, true) => None,
        (true, false) => Some(format!("{IDENTITY_FIELD} (first recorded)")),
        (false, true) => Some(format!("{IDENTITY_FIELD} (no longer recorded)")),
        (false, false) if previous == current => None,
        (false, false) => Some(IDENTITY_FIELD.to_string()),
    }
}

/// A history line that failed to parse.
#[derive(Debug, thiserror::Error)]
#[error("line {line}: {source}")]
pub struct BootHistoryParseError {
    /// 1-based line number of the first unparseable line.
    pub line: usize,
    #[source]
    source: serde_json::Error,
}

/// Parse a history file, oldest first.
///
/// # Errors
///
/// Returns the 1-based line number and cause of the first
/// unparseable line.
pub fn parse(text: &str) -> Result<Vec<BootHistoryEntry>, BootHistoryParseError> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| {
            serde_json::from_str(l).map_err(|source| BootHistoryParseError {
                line: i + 1,
                source,
            })
        })
        .collect()
}

/// Render one entry as the single line to append.
///
/// # Errors
///
/// Returns the serialization failure.
pub fn render_line(entry: &BootHistoryEntry) -> Result<String, serde_json::Error> {
    Ok(serde_json::to_string(entry)? + "\n")
}

#[cfg(test)]
#[path = "tests/boot_history_identity_tests.rs"]
mod identity_tests;
