//! Counting semaphore table.
//!
//! Wake-or-increment: a post with a parked waiter hands the slot
//! to the FIFO head rather than incrementing `count`. `max`
//! therefore bounds `count` only in the quiescent state; posts
//! consumed by waiters bypass the check.

use crate::ppu_thread::PpuThreadId;
use crate::sync_primitives::WaiterList;
use cellgov_mem::lanes::{source, LaneMap, LaneValue, ObjectLanes};

/// Outcome of a `try_wait` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemaphoreWait {
    /// Slot consumed.
    Acquired,
    /// Count was 0 or negative.
    Empty,
}

/// Outcome of a `post_and_wake_n` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemaphorePostN {
    /// Up to `count` waiters were dequeued and the leftover was
    /// added to `entry.count`.
    Posted {
        /// FIFO-order ids of the threads that consumed slots and
        /// must now be woken by the dispatcher.
        woken: Vec<PpuThreadId>,
        /// Number of slots that incremented the count.
        incremented: u32,
    },
    /// Post would push count past `max` (after consuming waiters);
    /// table unchanged.
    OverMax,
    /// Unknown id.
    Unknown,
}

/// Failure modes of [`SemaphoreTable::create_with_id`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SemaphoreCreateError {
    /// An entry with this id was already present; allocator bug
    /// (fires `debug_assert!`).
    #[error("semaphore create: {0}")]
    IdCollision(#[source] super::IdCollision),
    /// `initial > max`, or `max` was negative.
    #[error("semaphore create: invalid bounds")]
    InvalidBounds,
}

/// Failure modes of [`SemaphoreTable::enqueue_waiter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SemaphoreEnqueueError {
    /// No semaphore with this id.
    #[error("semaphore enqueue: unknown id")]
    UnknownId,
    /// Thread is already parked on this semaphore;
    /// dispatch-layer bug (fires `debug_assert!`).
    #[error("semaphore enqueue: duplicate waiter")]
    DuplicateWaiter,
}

/// A single counting semaphore.
///
/// Invariant: `count <= max` in the quiescent state. A negative initial
/// count stays negative until posts raise it; the console capture of
/// `tests/micro/lv2/lv2_semaphore_negative_initial` reads -1 back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemaphoreEntry {
    count: i32,
    max: i32,
    waiters: WaiterList,
}

impl SemaphoreEntry {
    fn new(initial: i32, max: i32) -> Self {
        Self {
            count: initial,
            max,
            waiters: WaiterList::new(),
        }
    }

    /// Current resource count.
    pub fn count(&self) -> i32 {
        self.count
    }

    /// Upper bound on `count` captured at create time.
    pub fn max(&self) -> i32 {
        self.max
    }

    /// Read-only view of the waiter list.
    pub fn waiters(&self) -> &WaiterList {
        &self.waiters
    }
}

/// Table of counting semaphores.
#[derive(Debug, Clone)]
pub struct SemaphoreTable {
    entries: LaneMap<u32, SemaphoreEntry>,
}

impl Default for SemaphoreTable {
    fn default() -> Self {
        Self {
            entries: LaneMap::new(source::SEMAPHORE, u64::from),
        }
    }
}

impl LaneValue for SemaphoreEntry {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.count as u32));
        lanes.lane(2, 0, u64::from(self.max as u32));
        self.waiters.push_lanes(lanes, 3);
    }
}

impl SemaphoreTable {
    /// Construct an empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert a fresh entry. See [`SemaphoreCreateError`].
    pub fn create_with_id(
        &mut self,
        id: u32,
        initial: i32,
        max: i32,
    ) -> Result<(), SemaphoreCreateError> {
        if self.entries.contains_key(id) {
            debug_assert!(
                false,
                "semaphore {:#x} already present at create_with_id",
                id,
            );
            return Err(SemaphoreCreateError::IdCollision(super::IdCollision { id }));
        }
        if initial > max || max < 0 {
            return Err(SemaphoreCreateError::InvalidBounds);
        }
        self.entries.insert(id, SemaphoreEntry::new(initial, max));
        Ok(())
    }

    /// Remove the entry; `None` if the id was unknown.
    ///
    /// Caller contract: dispatch rejects non-empty destroy with
    /// `CELL_EBUSY` (`debug_assert!` fires on violation). If
    /// bypassed in release, callers **must** drain
    /// `entry.waiters()` and wake each parked thread.
    pub fn destroy(&mut self, id: u32) -> Option<SemaphoreEntry> {
        let entry = self.entries.remove(id)?;
        debug_assert!(
            entry.waiters.is_empty(),
            "semaphore {:#x} destroyed with {} parked waiter(s)",
            id,
            entry.waiters.len(),
        );
        Some(entry)
    }

    /// Read-only lookup.
    pub fn lookup(&self, id: u32) -> Option<&SemaphoreEntry> {
        self.entries.get(id)
    }

    /// Number of tracked semaphores.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the table has no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Try to consume a slot; `None` if `id` is unknown.
    pub fn try_wait(&mut self, id: u32) -> Option<SemaphoreWait> {
        let mut entry = self.entries.get_mut(id)?;
        if entry.count > 0 {
            entry.count -= 1;
            Some(SemaphoreWait::Acquired)
        } else {
            Some(SemaphoreWait::Empty)
        }
    }

    /// Enqueue a waiter.
    pub fn enqueue_waiter(
        &mut self,
        id: u32,
        waiter: PpuThreadId,
    ) -> Result<(), SemaphoreEnqueueError> {
        let mut entry = self
            .entries
            .get_mut(id)
            .ok_or(SemaphoreEnqueueError::UnknownId)?;
        if entry.waiters.enqueue(waiter).is_err() {
            debug_assert!(
                false,
                "duplicate enqueue of {:?} on semaphore {:#x}",
                waiter, id,
            );
            return Err(SemaphoreEnqueueError::DuplicateWaiter);
        }
        Ok(())
    }

    /// Remove every waiter in `threads` from every semaphore,
    /// preserving the order of survivors; returns `(id, thread)`
    /// pairs in table order. Process-exit purge; no count repair is
    /// needed because a parked waiter never decrements `count`.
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

    /// Remove `waiter` from the waiter list without consuming a
    /// slot; `false` if the id is unknown or the thread is not
    /// parked. Timeout-expiry cancel; order-preserving for the
    /// rest, and no count repair is needed for the reason given on
    /// [`Self::purge_waiters_of`].
    pub fn remove_waiter(&mut self, id: u32, waiter: PpuThreadId) -> bool {
        let Some(mut entry) = self.entries.get_mut(id) else {
            return false;
        };
        entry.waiters.remove(waiter)
    }

    /// Post `count` slots. Wakes up to `count` FIFO waiters
    /// (without incrementing) and adds any leftover slots to
    /// `entry.count`. Returns `OverMax` if the leftover would push
    /// `count` past `max`.
    ///
    /// LV2 consults the post-increment view atomically: when
    /// `count + slots_after_wake > max` nothing is woken and the
    /// whole call fails. In the console capture of
    /// `tests/micro/lv2/lv2_semaphore_refusals_wakes`, a post of 4 to a
    /// `(0, 2)` semaphore that holds one waiter answers EBUSY and leaves
    /// that waiter parked. A post of 2 to a `(0, 1)` semaphore that
    /// holds two waiters wakes both. In the capture of
    /// `tests/micro/lv2/lv2_semaphore_negative_initial_wake`, a post of
    /// 1 to a `(-1, 4)` semaphore that holds one waiter wakes it and
    /// leaves the count at -1; the next post raises it to 0.
    pub fn post_and_wake_n(&mut self, id: u32, count: u32) -> SemaphorePostN {
        let Some(mut entry) = self.entries.get_mut(id) else {
            return SemaphorePostN::Unknown;
        };
        let waiters_to_wake = (entry.waiters.len() as u32).min(count);
        let leftover = count - waiters_to_wake;
        // A negative count from a negative initial count rises toward
        // 0; the sum is taken in i64 so neither sign wraps.
        let new_count = i64::from(entry.count) + i64::from(leftover);
        if new_count > i64::from(entry.max) {
            return SemaphorePostN::OverMax;
        }
        let mut woken = Vec::with_capacity(waiters_to_wake as usize);
        for _ in 0..waiters_to_wake {
            if let Some(t) = entry.waiters.dequeue_one() {
                woken.push(t);
            }
        }
        entry.count = new_count as i32;
        debug_assert!(
            entry.count <= entry.max,
            "semaphore {id:#x} count past max after post_and_wake_n: count={} max={}",
            entry.count,
            entry.max,
        );
        SemaphorePostN::Posted {
            woken,
            incremented: leftover,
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
#[path = "tests/semaphore_tests.rs"]
mod tests;
