//! Stable newtype identifiers for units, events, and sequence numbers.

/// A stable identifier for an execution unit.
///
/// The unit registry assigns a distinct id to each live unit in a runtime.
/// Comparison uses the underlying value. The registry assigns values in registration order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnitId(u64);

impl UnitId {
    /// Constructs an id from a raw value.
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

/// A stable event identifier. Use [`crate::OrderingKey`] to compare event order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EventId(u64);

impl EventId {
    /// Constructs an id from a raw value.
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

/// Final tie-break counter for [`crate::OrderingKey`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SequenceNumber(u64);

impl SequenceNumber {
    /// The first sequence number issued by a fresh runtime.
    pub const ZERO: Self = Self(0);

    /// Constructs a sequence number from a raw value.
    #[inline]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Underlying counter value.
    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// The successor sequence number, or `None` on overflow.
    #[inline]
    pub const fn next(self) -> Option<Self> {
        match self.0.checked_add(1) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }
}

#[cfg(test)]
#[path = "tests/ids_tests.rs"]
mod tests;
