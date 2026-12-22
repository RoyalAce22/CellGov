//! Deterministic state hashes for replay comparison.

/// A 64-bit state hash that stays deterministic across hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct StateHash(u64);

impl StateHash {
    /// Empty-state sentinel.
    pub const ZERO: Self = Self(0);

    /// Construct a `StateHash` from a raw 64-bit value.
    #[inline]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Underlying 64-bit value.
    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
#[path = "tests/hash_tests.rs"]
mod tests;
