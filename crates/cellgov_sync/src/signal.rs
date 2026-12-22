//! Signal notification identifiers and registers for OR updates in the commit pipeline.
//! The SPU's channel state handles the configured hardware mode. The runtime handles block and wake decisions.
//!
//! Facts: `hw.spu.signal_notification.facilities`, `hw.spu.signal_notification.channel_count`, `hw.spu.signal_notification.overwrite`.

/// Opaque identifier for a signal notification register in [`crate::Registry`].
/// Use `Option<SignalId>` to represent an absent register. The type has no `Default`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, derive_more::Display)]
#[display("{_0}")]
pub struct SignalId(u64);

impl SignalId {
    /// Construct from a raw value.
    #[inline]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Underlying id value.
    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

impl crate::registry::RegistryId for SignalId {
    fn new(raw: u64) -> Self {
        Self::new(raw)
    }
    fn raw(self) -> u64 {
        Self::raw(self)
    }
}

impl cellgov_mem::lanes::LaneValue for SignalRegister {
    fn lanes(&self, lanes: &mut cellgov_mem::lanes::ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.value));
    }
}

/// A 32-bit signal notification register that accumulates set bits.
///
/// [CBE-Handbook p:546 s:19.7] OR mode accumulates producer bits in the register.
/// The register starts at zero by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SignalRegister {
    value: u32,
}

impl SignalRegister {
    /// Construct a zero-valued register.
    #[inline]
    pub const fn new() -> Self {
        Self { value: 0 }
    }

    /// Construct a register pre-loaded with `value`.
    #[inline]
    pub const fn with_value(value: u32) -> Self {
        Self { value }
    }

    /// Current register value.
    #[inline]
    pub const fn value(self) -> u32 {
        self.value
    }

    /// Returns the register value after the OR update.
    #[inline]
    pub fn or_in(&mut self, bits: u32) -> u32 {
        self.value |= bits;
        self.value
    }

    /// Reset the register to zero.
    #[inline]
    pub fn clear(&mut self) {
        self.value = 0;
    }
}

#[cfg(test)]
#[path = "tests/signal_tests.rs"]
mod tests;
