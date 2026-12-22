//! Normalized event kinds and per-event records.

use serde::{Deserialize, Serialize};

/// Semantic event kinds for normalized comparison.
///
/// Runner adapters preserve kind, unit, and relative order during normalization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ObservedEventKind {
    /// A unit sent a mailbox message.
    MailboxSend,
    /// A unit received a mailbox message.
    MailboxReceive,
    /// A DMA transfer completed.
    DmaComplete,
    /// A unit was woken from a blocked state.
    UnitWake,
    /// A unit blocked on a sync primitive.
    UnitBlock,
}

/// Normalized event with a monotonic sequence index independent of guest time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ObservedEvent {
    /// What happened.
    pub kind: ObservedEventKind,
    /// Which unit was involved.
    pub unit: u64,
    /// Monotonic index within the observation.
    pub sequence: u32,
}

#[cfg(test)]
#[path = "tests/event_tests.rs"]
mod tests;
