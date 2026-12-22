//! Identifiers for barriers, mutexes, and semaphores owned by a registry.

/// Opaque identifier for a barrier-shaped synchronization primitive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, derive_more::Display)]
#[display("{_0}")]
pub struct BarrierId(u64);

impl BarrierId {
    /// Construct from a raw value.
    #[inline]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Identifier value for trace records and diagnostic output.
    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

impl crate::registry::RegistryId for BarrierId {
    fn new(raw: u64) -> Self {
        Self::new(raw)
    }
    fn raw(self) -> u64 {
        Self::raw(self)
    }
}

#[cfg(test)]
#[path = "tests/barrier_tests.rs"]
mod tests;
