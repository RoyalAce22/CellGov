//! Stores LV2 event queues and their waiters.
//! An entry can be empty or hold buffered payloads or parked waiters.
//! Payloads and waiters must never be present in the same entry.
//! A send delivers the payload directly when a waiter exists.

use crate::ppu_thread::PpuThreadId;
use std::collections::VecDeque;

use cellgov_mem::lanes::{source, LaneMap, LaneValue, ObjectLanes};

/// One queued event. Matches the `sys_event_t` layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventPayload {
    /// Source id.
    pub source: u64,
    /// First data word.
    pub data1: u64,
    /// Second data word.
    pub data2: u64,
    /// Third data word.
    pub data3: u64,
}

/// Outcome of a `try_receive` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventQueueReceive {
    /// Payload popped.
    Delivered(EventPayload),
    /// Queue empty.
    Empty,
}

/// Outcome of a `send_and_wake_or_enqueue` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventQueueSend {
    /// Payload handed directly to a parked waiter.
    Woke {
        /// Thread that received the payload.
        new_owner: PpuThreadId,
        /// Guest output pointer that the waiter supplied.
        out_ptr: u32,
        /// Payload to deliver on wake.
        payload: EventPayload,
    },
    /// The queue had no parked receiver and buffered the payload.
    Enqueued,
    /// Buffered payload count already equals `size`.
    Full,
    /// Unknown id.
    Unknown,
}

/// Failure modes of [`EventQueueTable::enqueue_waiter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EventQueueEnqueueError {
    /// No event queue with this id.
    #[error("event_queue enqueue: unknown id")]
    UnknownId,
    /// The thread already waits on this queue. A debug build panics on this invariant break.
    #[error("event_queue enqueue: duplicate waiter")]
    DuplicateWaiter,
}

/// A parked `sys_event_queue_receive` caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventQueueWaiter {
    /// Parked thread.
    pub thread: PpuThreadId,
    /// Guest address of the `sys_event_t` output buffer.
    pub out_ptr: u32,
}

/// A single event queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventQueueEntry {
    payloads: VecDeque<EventPayload>,
    waiters: VecDeque<EventQueueWaiter>,
    size: u32,
}

impl EventQueueEntry {
    fn new(size: u32) -> Self {
        Self {
            payloads: VecDeque::new(),
            waiters: VecDeque::new(),
            size,
        }
    }

    /// Maximum number of payloads the queue can buffer.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// Current number of buffered payloads.
    pub fn len(&self) -> usize {
        self.payloads.len()
    }

    /// Whether the payload buffer is empty. Does not consult the
    /// waiter list; use [`Self::is_inert`] at destruction sites.
    pub fn is_empty(&self) -> bool {
        self.payloads.is_empty()
    }

    /// Parked receivers in arrival order.
    pub fn waiters(&self) -> &VecDeque<EventQueueWaiter> {
        &self.waiters
    }

    /// Whether no threads are currently parked on receive.
    pub fn has_no_waiters(&self) -> bool {
        self.waiters.is_empty()
    }

    /// True when the queue has no payloads or waiters.
    pub fn is_inert(&self) -> bool {
        self.payloads.is_empty() && self.waiters.is_empty()
    }

    /// Read-only iterator over buffered payloads in arrival order.
    pub fn iter(&self) -> impl Iterator<Item = &EventPayload> {
        self.payloads.iter()
    }
}

/// Table of event queues.
#[derive(Debug, Clone)]
pub struct EventQueueTable {
    entries: LaneMap<u32, EventQueueEntry>,
}

impl Default for EventQueueTable {
    fn default() -> Self {
        Self {
            entries: LaneMap::new(source::EVENT_QUEUE, u64::from),
        }
    }
}

impl LaneValue for EventQueueEntry {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.size));
        lanes.lane(2, 0, self.payloads.len() as u64);
        for (slot, p) in self.payloads.iter().enumerate() {
            let slot = slot as u64;
            lanes.lane(3, slot, p.source);
            lanes.lane(4, slot, p.data1);
            lanes.lane(5, slot, p.data2);
            lanes.lane(6, slot, p.data3);
        }
        lanes.lane(7, 0, self.waiters.len() as u64);
        for (slot, w) in self.waiters.iter().enumerate() {
            lanes.lane(8, slot as u64, w.thread.raw());
            lanes.lane(9, slot as u64, u64::from(w.out_ptr));
        }
    }
}

impl EventQueueTable {
    /// Construct an empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert a fresh entry. Returns `false` if `id` is already
    /// present or `size == 0`.
    pub fn create_with_id(&mut self, id: u32, size: u32) -> bool {
        if self.entries.contains_key(id) || size == 0 {
            return false;
        }
        self.entries.insert(id, EventQueueEntry::new(size));
        true
    }

    /// Remove a queue or return `None` for an unknown id.
    ///
    /// The caller must refuse removal while receivers wait or use
    /// [`Self::destroy_with_waiters`] and wake each receiver.
    /// In a release build, callers that remove a queue with this method must
    /// wake any receivers in the returned entry.
    ///
    /// # Panics
    ///
    /// A debug build panics if the queue has a parked receiver.
    pub fn destroy(&mut self, id: u32) -> Option<EventQueueEntry> {
        let entry = self.entries.remove(id)?;
        debug_assert!(
            entry.waiters.is_empty(),
            "event queue {:#x} destroyed with {} parked waiter(s)",
            id,
            entry.waiters.len(),
        );
        Some(entry)
    }

    /// Remove a queue and return its parked receivers in FIFO order.
    /// The caller wakes each returned receiver. An unknown ID returns `None`.
    pub fn destroy_with_waiters(&mut self, id: u32) -> Option<Vec<EventQueueWaiter>> {
        let entry = self.entries.remove(id)?;
        Some(entry.waiters.into_iter().collect())
    }

    /// Read-only lookup.
    pub fn lookup(&self, id: u32) -> Option<&EventQueueEntry> {
        self.entries.get(id)
    }

    /// Number of tracked queues.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the table has no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Report `(payloads, waiters)` when an entry breaks the module's storage invariant.
    /// A queue in that state can strand a parked receiver.
    pub fn mutual_exclusion_break(&self, id: u32) -> Option<(usize, usize)> {
        let entry = self.entries.get(id)?;
        (!entry.waiters.is_empty() && !entry.payloads.is_empty())
            .then_some((entry.payloads.len(), entry.waiters.len()))
    }

    /// Try to pop a payload; `None` if `id` is unknown.
    pub fn try_receive(&mut self, id: u32) -> Option<EventQueueReceive> {
        let mut entry = self.entries.get_mut(id)?;
        debug_assert!(
            entry.waiters.is_empty() || entry.payloads.is_empty(),
            "event queue {:#x} has {} buffered payload(s) AND {} parked waiter(s)",
            id,
            entry.payloads.len(),
            entry.waiters.len(),
        );
        match entry.payloads.pop_front() {
            Some(p) => Some(EventQueueReceive::Delivered(p)),
            None => Some(EventQueueReceive::Empty),
        }
    }

    /// Drain up to `max` payloads in arrival order; `None` if
    /// `id` is unknown.
    pub fn try_receive_batch(&mut self, id: u32, max: usize) -> Option<Vec<EventPayload>> {
        let mut entry = self.entries.get_mut(id)?;
        debug_assert!(
            entry.waiters.is_empty() || entry.payloads.is_empty(),
            "event queue {:#x} has {} buffered payload(s) AND {} parked waiter(s)",
            id,
            entry.payloads.len(),
            entry.waiters.len(),
        );
        let n = entry.payloads.len().min(max);
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(entry.payloads.pop_front().expect("pop_front within len"));
        }
        Some(out)
    }

    /// Queue a receiver after [`Self::try_receive`] returns [`EventQueueReceive::Empty`].
    ///
    /// # Errors
    ///
    /// See [`EventQueueEnqueueError`] for an unknown queue or a duplicate waiter.
    ///
    /// # Panics
    ///
    /// A debug build panics if the queue holds a payload or already holds this waiter.
    pub fn enqueue_waiter(
        &mut self,
        id: u32,
        thread: PpuThreadId,
        out_ptr: u32,
    ) -> Result<(), EventQueueEnqueueError> {
        let mut entry = self
            .entries
            .get_mut(id)
            .ok_or(EventQueueEnqueueError::UnknownId)?;
        debug_assert!(
            entry.payloads.is_empty(),
            "thread {:?} enqueued on event queue {:#x} with {} buffered payload(s)",
            thread,
            id,
            entry.payloads.len(),
        );
        if entry.waiters.iter().any(|w| w.thread == thread) {
            debug_assert!(
                false,
                "duplicate enqueue of {:?} on event queue {:#x}",
                thread, id,
            );
            return Err(EventQueueEnqueueError::DuplicateWaiter);
        }
        entry
            .waiters
            .push_back(EventQueueWaiter { thread, out_ptr });
        Ok(())
    }

    /// Remove a timed-out receiver without delivering an event.
    /// This preserves the order of the remaining waiters.
    /// Returns `None` if the queue or receiver is absent.
    pub fn remove_waiter(&mut self, id: u32, thread: PpuThreadId) -> Option<EventQueueWaiter> {
        let mut entry = self.entries.get_mut(id)?;
        let pos = entry.waiters.iter().position(|w| w.thread == thread)?;
        entry.waiters.remove(pos)
    }

    /// Cancel matching receivers on process exit without delivering events.
    /// The result lists `(id, thread)` pairs by queue ID, then by waiter order.
    /// Each queue preserves its other waiters and buffered payloads.
    #[must_use = "the purged pairs are the only witness that these wakes were cancelled"]
    pub fn purge_waiters_of(
        &mut self,
        threads: &std::collections::BTreeSet<PpuThreadId>,
    ) -> Vec<(u32, PpuThreadId)> {
        let mut removed = Vec::new();
        self.entries.for_each_mut(|id, entry| {
            entry.waiters.retain(|w| {
                if threads.contains(&w.thread) {
                    removed.push((id, w.thread));
                    false
                } else {
                    true
                }
            });
        });
        removed
    }

    /// Send a payload to the first parked receiver or the queue's payload buffer.
    /// [`EventQueueSend`] names the outcome.
    pub fn send_and_wake_or_enqueue(&mut self, id: u32, payload: EventPayload) -> EventQueueSend {
        let Some(mut entry) = self.entries.get_mut(id) else {
            return EventQueueSend::Unknown;
        };
        match entry.waiters.pop_front() {
            Some(waiter) => EventQueueSend::Woke {
                new_owner: waiter.thread,
                out_ptr: waiter.out_ptr,
                payload,
            },
            None => {
                if entry.payloads.len() >= entry.size as usize {
                    EventQueueSend::Full
                } else {
                    entry.payloads.push_back(payload);
                    EventQueueSend::Enqueued
                }
            }
        }
    }

    /// The table's partial of the sync-state sum.
    pub fn sync_partial(&self) -> u128 {
        self.entries.partial()
    }

    /// [`Self::sync_partial`] computed from every entry.
    pub fn sync_partial_from_scratch(&self) -> u128 {
        self.entries.partial_from_scratch()
    }
}

#[cfg(test)]
#[path = "tests/event_queue_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/event_queue_exclusion_tests.rs"]
mod exclusion_tests;
