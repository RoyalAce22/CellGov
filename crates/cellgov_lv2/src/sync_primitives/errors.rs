//! Shared error types for the sync-primitive tables.

use crate::ppu_thread::PpuThreadId;

/// [`super::WaiterList::enqueue`] refuses a thread that already waits on that list.
///
/// Report this error through `record_invariant_break`.
/// Otherwise the second wait loses its `PendingResponse`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("thread {id:?} already parked")]
pub struct DuplicateEnqueue {
    /// ID of the thread with a pending wait.
    pub id: PpuThreadId,
}

/// `create_with_id` refuses an ID that already has a live table entry.
///
/// Tables that return this error:
///
/// - [`super::mutex`]
/// - [`super::event_flag`]
/// - [`super::semaphore`]
/// - [`super::cond`]
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("id 0x{id:08x} already allocated")]
pub struct IdCollision {
    /// ID that the dispatch layer tried to allocate again.
    pub id: u32,
}
