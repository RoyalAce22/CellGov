//! PPU thread park reasons and their fixed-width payloads.

use super::id::PpuThreadId;

/// The guest condition that a blocked PPU thread waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuestBlockReason {
    /// Waiting for `target` to call `sys_ppu_thread_exit`.
    WaitingOnJoin {
        /// Thread whose exit this waiter is parked on.
        target: PpuThreadId,
    },
    /// Waiting for `sys_lwmutex_unlock` on `id`.
    WaitingOnLwMutex {
        /// Lightweight mutex guest id.
        id: u32,
    },
    /// Waiting for `sys_mutex_unlock` on `id`.
    WaitingOnMutex {
        /// Heavy mutex guest id.
        id: u32,
    },
    /// A slot from `sys_semaphore_post` on `id` releases the thread.
    WaitingOnSemaphore {
        /// Semaphore guest id.
        id: u32,
    },
    /// Waiting for `sys_event_queue_send` to deliver a payload
    /// on `id`.
    WaitingOnEventQueue {
        /// Event queue guest id.
        id: u32,
    },
    /// A `sys_event_flag_set` call on `id` releases the thread when the bits match `mask` under `mode`.
    WaitingOnEventFlag {
        /// Event flag guest id.
        id: u32,
        /// Bit mask evaluated under `mode`.
        mask: u64,
        /// Match plus clear-on-wake policy.
        mode: EventFlagWaitMode,
    },
    /// A `sys_cond_signal` or `sys_cond_signal_all` call on `cond_id` wakes the thread.
    /// On a wake, the thread must reacquire `mutex_id` before it can continue.
    WaitingOnCond {
        /// Cond guest id.
        cond_id: u32,
        /// Heavy mutex released at `cond_wait` entry.
        mutex_id: u32,
    },
}

impl GuestBlockReason {
    /// Distinct nonzero tag for each block reason in the sync-state hash.
    pub fn stable_tag(&self) -> u8 {
        match self {
            GuestBlockReason::WaitingOnJoin { .. } => 1,
            GuestBlockReason::WaitingOnLwMutex { .. } => 2,
            GuestBlockReason::WaitingOnMutex { .. } => 3,
            GuestBlockReason::WaitingOnSemaphore { .. } => 4,
            GuestBlockReason::WaitingOnEventQueue { .. } => 5,
            GuestBlockReason::WaitingOnEventFlag { .. } => 6,
            GuestBlockReason::WaitingOnCond { .. } => 7,
        }
    }
}

/// Match and clear rules for an event flag wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventFlagWaitMode {
    /// If every bit in `mask` has value 1, the flag matches.
    /// A match leaves the flag unchanged.
    AndNoClear,
    /// If every bit in `mask` has value 1, the flag matches.
    /// A match clears the matched bits.
    AndClear,
    /// If any bit in `mask` has value 1, the flag matches.
    /// A match leaves the flag unchanged.
    OrNoClear,
    /// If any bit in `mask` has value 1, the flag matches.
    /// A match clears the matched bits.
    OrClear,
    /// If every bit in `mask` has value 1, the flag matches.
    /// A match clears the entire flag.
    AndClearAll,
    /// If any bit in `mask` has value 1, the flag matches.
    /// A match clears the entire flag.
    OrClearAll,
}

impl EventFlagWaitMode {
    /// Stable tag for the event flag policy in the sync-state hash.
    pub fn stable_tag(self) -> u8 {
        match self {
            EventFlagWaitMode::AndNoClear => 0,
            EventFlagWaitMode::AndClear => 1,
            EventFlagWaitMode::OrNoClear => 2,
            EventFlagWaitMode::OrClear => 3,
            EventFlagWaitMode::AndClearAll => 4,
            EventFlagWaitMode::OrClearAll => 5,
        }
    }
}

/// Width in bytes of every encoded [`GuestBlockReason`] payload.
pub(super) const BLOCK_REASON_PAYLOAD_WIDTH: usize = 24;

/// Encodes the fields of a [`GuestBlockReason`] without its tag.
/// Unused bytes remain zero.
pub(super) fn block_reason_payload(reason: &GuestBlockReason) -> [u8; BLOCK_REASON_PAYLOAD_WIDTH] {
    let mut p = [0u8; BLOCK_REASON_PAYLOAD_WIDTH];
    match *reason {
        GuestBlockReason::WaitingOnJoin { target } => {
            p[0..8].copy_from_slice(&target.raw().to_le_bytes());
        }
        GuestBlockReason::WaitingOnLwMutex { id } => {
            p[0..4].copy_from_slice(&id.to_le_bytes());
        }
        GuestBlockReason::WaitingOnMutex { id } => {
            p[0..4].copy_from_slice(&id.to_le_bytes());
        }
        GuestBlockReason::WaitingOnSemaphore { id } => {
            p[0..4].copy_from_slice(&id.to_le_bytes());
        }
        GuestBlockReason::WaitingOnEventQueue { id } => {
            p[0..4].copy_from_slice(&id.to_le_bytes());
        }
        GuestBlockReason::WaitingOnEventFlag { id, mask, mode } => {
            p[0..4].copy_from_slice(&id.to_le_bytes());
            p[4..12].copy_from_slice(&mask.to_le_bytes());
            p[12] = mode.stable_tag();
        }
        GuestBlockReason::WaitingOnCond { cond_id, mutex_id } => {
            p[0..4].copy_from_slice(&cond_id.to_le_bytes());
            p[4..8].copy_from_slice(&mutex_id.to_le_bytes());
        }
    }
    p
}

#[cfg(test)]
#[path = "tests/block_reason_tests.rs"]
mod tests;
