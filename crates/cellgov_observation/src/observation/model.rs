//! The observation record and its metadata.

use serde::{Deserialize, Serialize};

use crate::identity::RunIdentity;
use crate::observation::event::ObservedEvent;
use crate::observation::hashes::ObservedHashes;
use crate::observation::memory::NamedMemoryRegion;
use crate::observation::outcome::ObservedOutcome;

/// Per-run metadata recorded alongside an [`Observation`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservationMetadata {
    /// Stable runner identifier, compared verbatim across runs.
    pub runner: String,
    /// `None` when the runner does not expose a step count.
    pub steps: Option<usize>,
}

/// Normalized observation from a single test run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Observation {
    /// How the run terminated.
    pub outcome: ObservedOutcome,
    /// End-of-run snapshots of the regions declared in the manifest,
    /// in manifest order.
    pub memory_regions: Vec<NamedMemoryRegion>,
    /// Observable events emitted during the run, in dispatch order.
    pub events: Vec<ObservedEvent>,
    /// `None` when the runner supplies no internal state hashes.
    pub state_hashes: Option<ObservedHashes>,
    /// Per-run metadata: runner identity and optional step count.
    pub metadata: ObservationMetadata,
    /// `sys_tty_write` byte stream in dispatch order; empty when no
    /// TTY output was captured.
    #[serde(default)]
    pub tty_log: Vec<u8>,
    /// Which firmware and title version the run composed; see
    /// [`RunIdentity`] for when it is empty.
    #[serde(flatten)]
    pub identity: RunIdentity,
    /// Firmware version for unmanaged firmware. A managed version appears in [`Self::identity`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_firmware: Option<String>,
}

#[cfg(test)]
#[path = "tests/model_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/model_identity_tests.rs"]
mod identity_tests;
