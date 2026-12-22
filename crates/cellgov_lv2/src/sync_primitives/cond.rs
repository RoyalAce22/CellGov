//! Stores condition variables and their waiter lists. The dispatch layer releases
//! and reacquires the associated mutex. A signal can dequeue only threads already waiting.

use crate::dispatch::CondMutexKind;
use crate::ppu_thread::PpuThreadId;
use crate::sync_primitives::WaiterList;
use cellgov_mem::lanes::{source, LaneMap, LaneValue, ObjectLanes};

/// A single condition variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CondEntry {
    mutex_id: u32,
    mutex_kind: CondMutexKind,
    waiters: WaiterList,
}

impl CondEntry {
    fn new(mutex_id: u32, mutex_kind: CondMutexKind) -> Self {
        Self {
            mutex_id,
            mutex_kind,
            waiters: WaiterList::new(),
        }
    }

    /// Guest id of the associated mutex.
    pub fn mutex_id(&self) -> u32 {
        self.mutex_id
    }

    /// Identifies the table that holds the associated mutex. Both tables use ids from the shared kernel-object allocator.
    pub fn mutex_kind(&self) -> CondMutexKind {
        self.mutex_kind
    }

    /// Read-only view of the waiter list.
    pub fn waiters(&self) -> &WaiterList {
        &self.waiters
    }
}

/// Refusal from [`CondTable::create_with_id`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CondCreateError {
    /// The id already has the same mutex binding.
    #[error("cond create: redundant registration")]
    RedundantRegistration,
    /// The id already has a different mutex binding.
    #[error("cond create: {collision} (existing bound to mutex 0x{existing_mutex_id:08x} kind {existing_mutex_kind:?})")]
    IdCollision {
        /// Underlying id-collision diagnostic shared across primitives.
        #[source]
        collision: super::IdCollision,
        /// `mutex_id` of the pre-existing entry.
        existing_mutex_id: u32,
        /// `mutex_kind` of the pre-existing entry.
        existing_mutex_kind: CondMutexKind,
    },
}

/// Failure modes of [`CondTable::enqueue_waiter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CondEnqueueError {
    /// No condition variable has this id.
    #[error("cond enqueue: unknown id")]
    UnknownId,
    /// The thread already waits on this condition variable. See [`CondTable::enqueue_waiter`].
    #[error("cond enqueue: duplicate waiter")]
    DuplicateWaiter,
}

/// Failure modes of [`CondTable::signal_to`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CondSignalToError {
    /// No condition variable has this id.
    #[error("cond signal-to: unknown id")]
    UnknownId,
    /// The waiter list does not contain `target`.
    #[error("cond signal-to: target not waiting")]
    TargetNotWaiting,
}

/// Table of condition variables.
#[derive(Debug, Clone)]
pub struct CondTable {
    entries: LaneMap<u32, CondEntry>,
}

impl Default for CondTable {
    fn default() -> Self {
        Self {
            entries: LaneMap::new(source::COND, u64::from),
        }
    }
}

impl LaneValue for CondEntry {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.mutex_id));
        lanes.lane(2, 0, self.mutex_kind as u64 + 1);
        self.waiters.push_lanes(lanes, 3);
    }
}

impl CondTable {
    /// Construct an empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a condition variable with its associated mutex.
    ///
    /// # Errors
    /// If the id already exists, release builds return a [`CondCreateError`] and keep the existing entry.
    ///
    /// # Panics
    /// Panics in debug builds if the id already exists.
    pub fn create_with_id(
        &mut self,
        id: u32,
        mutex_id: u32,
        mutex_kind: CondMutexKind,
    ) -> Result<(), CondCreateError> {
        if let Some(existing) = self.entries.get(id) {
            if existing.mutex_id == mutex_id && existing.mutex_kind == mutex_kind {
                debug_assert!(
                    false,
                    "cond {:#x} redundantly registered (mutex_id={} kind={:?})",
                    id, mutex_id, mutex_kind,
                );
                return Err(CondCreateError::RedundantRegistration);
            }
            debug_assert!(
                false,
                "cond {:#x} collides: new (mutex_id={} kind={:?}) vs existing (mutex_id={} kind={:?})",
                id, mutex_id, mutex_kind, existing.mutex_id, existing.mutex_kind,
            );
            return Err(CondCreateError::IdCollision {
                collision: super::IdCollision { id },
                existing_mutex_id: existing.mutex_id,
                existing_mutex_kind: existing.mutex_kind,
            });
        }
        self.entries
            .insert(id, CondEntry::new(mutex_id, mutex_kind));
        Ok(())
    }

    /// Remove a condition variable by id.
    ///
    /// Returns `None` for an unknown id. The caller must refuse removal while the waiter list is nonempty.
    /// In release builds, if removal leaves waiters, the caller must wake each thread in `entry.waiters()`.
    ///
    /// # Panics
    /// Panics in debug builds if the entry holds waiters.
    pub fn destroy(&mut self, id: u32) -> Option<CondEntry> {
        let entry = self.entries.remove(id)?;
        debug_assert!(
            entry.waiters.is_empty(),
            "cond {:#x} destroyed with {} parked waiter(s)",
            id,
            entry.waiters.len(),
        );
        Some(entry)
    }

    /// Read-only lookup.
    pub fn lookup(&self, id: u32) -> Option<&CondEntry> {
        self.entries.get(id)
    }

    /// Number of condition variables.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the table has no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Add a thread to the end of the waiter list.
    ///
    /// # Errors
    /// - [`CondEnqueueError::UnknownId`] if the id is unknown.
    /// - In release builds, [`CondEnqueueError::DuplicateWaiter`] if the thread already waits on this condition variable.
    ///
    /// # Panics
    /// Panics in debug builds if the waiter is already on the list.
    pub fn enqueue_waiter(&mut self, id: u32, waiter: PpuThreadId) -> Result<(), CondEnqueueError> {
        let mut entry = self
            .entries
            .get_mut(id)
            .ok_or(CondEnqueueError::UnknownId)?;
        if entry.waiters.enqueue(waiter).is_err() {
            debug_assert!(false, "duplicate enqueue of {:?} on cond {:#x}", waiter, id,);
            return Err(CondEnqueueError::DuplicateWaiter);
        }
        Ok(())
    }

    /// Remove the first waiter in FIFO order.
    ///
    /// Returns `None` in either case:
    ///
    /// - The id is unknown.
    /// - The waiter list is empty.
    pub fn signal_one(&mut self, id: u32) -> Option<PpuThreadId> {
        let mut entry = self.entries.get_mut(id)?;
        entry.waiters.dequeue_one()
    }

    /// Drain the waiter list in FIFO order.
    ///
    /// An unknown id returns `None`. An empty waiter list returns `Some` with an empty vector.
    pub fn signal_all(&mut self, id: u32) -> Option<Vec<PpuThreadId>> {
        let mut entry = self.entries.get_mut(id)?;
        Some(entry.waiters.drain_all().collect())
    }

    /// Remove waiters for exiting threads from all condition variables.
    ///
    /// Returns `(id, thread)` pairs in table order and FIFO order within each entry.
    /// The other waiters keep their order.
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

    /// Remove `target` from the waiter list.
    ///
    /// # Errors
    /// - [`CondSignalToError::UnknownId`] if the id is unknown.
    /// - [`CondSignalToError::TargetNotWaiting`] if the waiter list does not contain `target`.
    pub fn signal_to(&mut self, id: u32, target: PpuThreadId) -> Result<(), CondSignalToError> {
        let mut entry = self
            .entries
            .get_mut(id)
            .ok_or(CondSignalToError::UnknownId)?;
        if entry.waiters.remove(target) {
            Ok(())
        } else {
            Err(CondSignalToError::TargetNotWaiting)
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
#[path = "tests/cond_tests.rs"]
mod tests;
