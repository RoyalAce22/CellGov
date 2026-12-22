//! Kernel state for lightweight mutexes. This module owns the pending signal
//! and sleep queue. The user-space wrapper checks ownership and recursion.

use crate::ppu_thread::PpuThreadId;
use crate::sync_primitives::WaiterList;
use cellgov_mem::lanes::{source, LaneMap, LaneValue, ObjectLanes};

/// Outcome of a `try_acquire` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LwMutexAcquire {
    /// Acquisition consumes the pending signal and lets the caller proceed.
    Acquired,
    /// No signal pending.
    Contended,
}

/// Outcome of an `acquire_or_enqueue` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LwMutexAcquireOrEnqueue {
    /// Acquisition consumes the pending signal and lets the caller proceed.
    Acquired,
    /// Park the caller after it joins the sleep queue.
    Enqueued,
    /// Caller is already parked on this mutex; dispatch-layer bug.
    WouldDeadlock,
    /// Unknown id.
    Unknown,
}

/// Outcome of a `release_and_wake_next` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LwMutexRelease {
    /// The sleep queue was empty and the release left a pending signal.
    Signaled,
    /// Wake `new_owner` to complete the lock handoff.
    Transferred {
        /// Thread that was at the head of the sleep queue.
        new_owner: PpuThreadId,
    },
    /// Unknown id.
    Unknown,
}

/// Failure modes of [`LwMutexTable::enqueue_waiter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LwMutexEnqueueError {
    /// No lwmutex with this id.
    #[error("lwmutex enqueue: unknown id")]
    UnknownId,
    /// The thread already belongs to the sleep queue.
    #[error("lwmutex enqueue: duplicate waiter")]
    DuplicateWaiter,
}

/// A single lightweight mutex.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LwMutexEntry {
    signaled: bool,
    waiters: WaiterList,
}

impl LwMutexEntry {
    fn new() -> Self {
        Self {
            signaled: false,
            waiters: WaiterList::new(),
        }
    }

    /// Whether a wake is pending for the next lock-call.
    pub fn signaled(&self) -> bool {
        self.signaled
    }

    /// The kernel sleep queue.
    pub fn waiters(&self) -> &WaiterList {
        &self.waiters
    }
}

impl LaneValue for LwMutexEntry {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.signaled));
        self.waiters.push_lanes(lanes, 2);
    }
}

/// Table of lightweight mutexes.
#[derive(Debug, Clone)]
pub struct LwMutexTable {
    entries: LaneMap<u32, LwMutexEntry>,
    /// See [`Self::acquires_count`].
    acquires_count: u64,
    /// See [`Self::releases_count`].
    releases_count: u64,
}

impl Default for LwMutexTable {
    fn default() -> Self {
        Self {
            entries: LaneMap::new(source::LWMUTEX, u64::from),
            acquires_count: 0,
            releases_count: 0,
        }
    }
}

impl LwMutexTable {
    /// Construct an empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Counts calls to [`Self::acquire_or_enqueue`] and [`Self::enqueue_waiter`].
    /// [`Self::sync_partial`] excludes this counter.
    #[inline]
    pub fn acquires_count(&self) -> u64 {
        self.acquires_count
    }

    /// Counts calls to [`Self::release_and_wake_next`].
    /// [`Self::sync_partial`] excludes this counter.
    #[inline]
    pub fn releases_count(&self) -> u64 {
        self.releases_count
    }

    /// Create the entry for the minted `id`; `false`, with the table
    /// unchanged, when an entry already holds it.
    pub fn create_with_id(&mut self, id: u32) -> bool {
        if self.entries.contains_key(id) {
            return false;
        }
        self.entries.insert(id, LwMutexEntry::new());
        true
    }

    /// Removes a mutex or returns `None` for an unknown id.
    ///
    /// Check that the sleep queue is empty before calling.
    /// In release builds, if you remove an entry with sleepers, drain its
    /// queue and wake each sleeper.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if the sleep queue contains a thread.
    pub fn destroy(&mut self, id: u32) -> Option<LwMutexEntry> {
        let entry = self.entries.remove(id)?;
        debug_assert!(
            entry.waiters.is_empty(),
            "lwmutex {:#x} destroyed with {} parked waiter(s)",
            id,
            entry.waiters.len(),
        );
        Some(entry)
    }

    /// Read-only lookup.
    pub fn lookup(&self, id: u32) -> Option<&LwMutexEntry> {
        self.entries.get(id)
    }

    /// Number of tracked mutexes.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the table has no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Iterate ids in ascending order.
    pub fn iter_ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.entries.keys()
    }

    /// Tries to consume a signal without joining the sleep queue.
    /// The user-space wrapper handles ownership and recursion checks.
    pub fn try_acquire(&mut self, id: u32, _caller: PpuThreadId) -> Option<LwMutexAcquire> {
        let mut entry = self.entries.get_mut(id)?;
        if entry.signaled {
            entry.signaled = false;
            Some(LwMutexAcquire::Acquired)
        } else {
            Some(LwMutexAcquire::Contended)
        }
    }

    /// Atomic acquire-or-park.
    ///
    /// The duplicate check takes `O(n)` time.
    pub fn acquire_or_enqueue(&mut self, id: u32, caller: PpuThreadId) -> LwMutexAcquireOrEnqueue {
        self.acquires_count = self.acquires_count.wrapping_add(1);
        let Some(mut entry) = self.entries.get_mut(id) else {
            return LwMutexAcquireOrEnqueue::Unknown;
        };
        if entry.signaled {
            entry.signaled = false;
            return LwMutexAcquireOrEnqueue::Acquired;
        }
        if entry.waiters.contains(caller) {
            return LwMutexAcquireOrEnqueue::WouldDeadlock;
        }
        if entry.waiters.enqueue(caller).is_err() {
            debug_assert!(
                false,
                "contains guard broken for lwmutex {id:#x} caller {caller:?}"
            );
        }
        LwMutexAcquireOrEnqueue::Enqueued
    }

    /// Adds a sleeper without consuming a pending signal.
    /// For blocking lock calls, use [`Self::acquire_or_enqueue`].
    ///
    /// # Errors
    ///
    /// Returns [`LwMutexEnqueueError::UnknownId`] if `id` is absent.
    /// In release builds, returns [`LwMutexEnqueueError::DuplicateWaiter`]
    /// if `waiter` is already in the sleep queue.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `waiter` is already in the sleep queue.
    pub fn enqueue_waiter(
        &mut self,
        id: u32,
        waiter: PpuThreadId,
    ) -> Result<(), LwMutexEnqueueError> {
        self.acquires_count = self.acquires_count.wrapping_add(1);
        let mut entry = self
            .entries
            .get_mut(id)
            .ok_or(LwMutexEnqueueError::UnknownId)?;
        if entry.waiters.enqueue(waiter).is_err() {
            debug_assert!(
                false,
                "duplicate enqueue of {:?} on lwmutex {:#x}",
                waiter, id,
            );
            return Err(LwMutexEnqueueError::DuplicateWaiter);
        }
        Ok(())
    }

    /// Removes sleepers for process exit and returns `(id, thread)` pairs in table order.
    /// Each mutex keeps its signal and the order of its remaining sleepers.
    #[must_use = "the purged pairs are the only witness that these wakes were cancelled"]
    pub fn purge_waiters_of(
        &mut self,
        threads: &std::collections::BTreeSet<PpuThreadId>,
    ) -> Vec<(u32, PpuThreadId)> {
        let mut removed = Vec::new();
        self.entries.for_each_mut(|id, entry| {
            for thread in entry.waiters.remove_set(threads) {
                removed.push((id, thread));
            }
        });
        removed
    }

    /// Cancels a sleeper after a timeout.
    /// The cancellation leaves the lock ungranted and the other sleepers in order.
    /// Returns `false` if the mutex or sleeper is absent.
    pub fn remove_waiter(&mut self, id: u32, waiter: PpuThreadId) -> bool {
        let Some(mut entry) = self.entries.get_mut(id) else {
            return false;
        };
        entry.waiters.remove(waiter)
    }

    /// Returns the next sleeper to wake or leaves a signal for the next lock.
    /// The user-space unlock wrapper checks ownership. The condition variable
    /// wait path also calls this method.
    pub fn release_and_wake_next(&mut self, id: u32, _caller: PpuThreadId) -> LwMutexRelease {
        self.releases_count = self.releases_count.wrapping_add(1);
        let Some(mut entry) = self.entries.get_mut(id) else {
            return LwMutexRelease::Unknown;
        };
        match entry.waiters.dequeue_one() {
            Some(new_owner) => LwMutexRelease::Transferred { new_owner },
            None => {
                entry.signaled = true;
                LwMutexRelease::Signaled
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
#[path = "tests/lwmutex_tests.rs"]
mod tests;
