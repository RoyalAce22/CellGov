//! Global ordering key for guest-visible events.

use crate::ids::{SequenceNumber, UnitId};
use crate::priority::PriorityClass;
use cellgov_time::GuestTicks;

/// Total order over guest-visible events.
///
/// Field declaration order defines the tie-break order. Lower keys sort first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OrderingKey {
    /// Guest time at which the event becomes visible.
    pub timestamp: GuestTicks,
    /// Event priority. See [`PriorityClass`] for its order.
    pub priority: PriorityClass,
    /// Source unit id.
    pub source: UnitId,
    /// Sequence number for the final tie-break.
    pub sequence: SequenceNumber,
}

impl OrderingKey {
    /// Construct from the four tiers in declaration order.
    #[inline]
    pub const fn new(
        timestamp: GuestTicks,
        priority: PriorityClass,
        source: UnitId,
        sequence: SequenceNumber,
    ) -> Self {
        Self {
            timestamp,
            priority,
            source,
            sequence,
        }
    }
}

#[cfg(test)]
#[path = "tests/ordering_tests.rs"]
mod tests;
