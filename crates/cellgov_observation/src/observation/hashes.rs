//! CellGov-side state hashes and the serde bridge for `StateHash`.

use cellgov_trace::StateHash;
use serde::{Deserialize, Serialize};

mod state_hash_serde {
    use cellgov_trace::StateHash;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(hash: &StateHash, s: S) -> Result<S::Ok, S::Error> {
        hash.raw().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<StateHash, D::Error> {
        u64::deserialize(d).map(StateHash::new)
    }
}

/// CellGov state hashes for comparison between runs from the same runner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedHashes {
    /// Hash of committed guest memory.
    #[serde(with = "state_hash_serde")]
    pub memory: StateHash,
    /// Hash of all unit status values.
    #[serde(with = "state_hash_serde")]
    pub unit_status: StateHash,
    /// Hash of sync primitive state.
    #[serde(with = "state_hash_serde")]
    pub sync: StateHash,
    /// Scheme for all three hashes. The reader uses [`LEGACY_CHECKPOINT_HASH_SCHEME`]
    /// when an observation lacks this field.
    #[serde(default = "legacy_checkpoint_hash_scheme")]
    pub scheme: u64,
}

/// Commit-checkpoint scheme ID for observation hashes and the trace's runnable-queue hash.
/// This scheme varies independently from instruction-level hashes. See [`cellgov_mem::scheme`].
pub const CHECKPOINT_HASH_SCHEME: u64 = {
    let mut h = cellgov_mem::Fnv1aHasher::new();
    h.write(cellgov_mem::scheme::CHECKPOINT_TAG);
    h.finish()
};

/// Scheme id of the commit-checkpoint hashes before the per-page memory
/// hash, and so of every observation that names no scheme.
pub const LEGACY_CHECKPOINT_HASH_SCHEME: u64 = {
    let mut h = cellgov_mem::Fnv1aHasher::new();
    h.write(b"cellgov-checkpoint-fnv1a/v1");
    h.finish()
};

fn legacy_checkpoint_hash_scheme() -> u64 {
    LEGACY_CHECKPOINT_HASH_SCHEME
}
