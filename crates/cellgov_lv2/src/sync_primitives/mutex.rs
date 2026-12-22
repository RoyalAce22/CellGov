//! Tracks heavyweight mutexes under a distinct class tag in the shared kernel-object allocator.

use crate::ppu_thread::PpuThreadId;
use crate::sync_primitives::WaiterList;
use cellgov_mem::lanes::{source, LaneMap, LaneValue, ObjectLanes};

/// Outcome of a `try_acquire` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutexAcquire {
    /// Caller is now the owner.
    Acquired,
    /// Mutex is owned.
    Contended,
}

/// Outcome of an `acquire_or_enqueue` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutexAcquireOrEnqueue {
    /// Caller is now the owner.
    Acquired,
    /// Caller was appended to the waiter list.
    Enqueued,
    /// Owner re-locked a recursive mutex; the lock count grew.
    Recursed,
    /// Recursive re-lock would overflow the lock count.
    CountSaturated,
    /// Caller already holds a non-recursive mutex or is already
    /// parked.
    WouldDeadlock,
    /// Unknown id.
    Unknown,
}

/// Outcome of a `release_and_wake_next` call.
#[must_use = "ignoring a MutexRelease drops the wake-up for any transferred owner"]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutexRelease {
    /// The mutex has no owner, and no waiter needs a wake.
    Freed,
    /// Wake `new_owner`, which now owns the mutex.
    Transferred {
        /// Thread that just became the owner.
        new_owner: PpuThreadId,
    },
    /// Caller did not own the mutex.
    NotOwner,
    /// Unknown id.
    Unknown,
}

/// Failure modes of [`MutexTable::create_with_id`].
///
/// `IdCollision` indicates an allocator bug; `debug_assert!`
/// fires. Release keeps the existing entry and returns `Err`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MutexCreateError {
    /// An entry with this id was already present.
    #[error("mutex create: {0}")]
    IdCollision(#[source] super::IdCollision),
}

/// Failure modes of [`MutexTable::enqueue_waiter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MutexEnqueueError {
    /// No mutex with this id.
    #[error("mutex enqueue: unknown id")]
    UnknownId,
    /// Thread is already on the waiter list. Always state
    /// corruption; callers route to `record_invariant_break`.
    #[error("mutex enqueue: duplicate waiter")]
    DuplicateWaiter,
    /// Thread is the current owner. Reachable from guest
    /// recursive-lock attempts.
    #[error("mutex enqueue: waiter is owner")]
    WaiterIsOwner,
}

/// Attribute bag captured from `sys_mutex_create`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MutexAttrs {
    /// Priority-ordering policy; diagnostic only.
    pub priority_policy: u32,
    /// Owner re-locks count instead of deadlocking.
    pub recursive: bool,
    /// Raw protocol bits; diagnostic only.
    pub protocol: u32,
    /// Created process-shared. Only such a mutex binds a process-shared
    /// cond.
    pub process_shared: bool,
}

/// A single heavy mutex.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MutexEntry {
    owner: Option<PpuThreadId>,
    waiters: WaiterList,
    attrs: MutexAttrs,
    lock_count: u32,
    /// Conds created on this mutex and not yet destroyed.
    live_conds: u32,
    /// Set once a cond binding outlives its cond; see
    /// [`MutexTable::bind_cond`].
    retains_cond_binding: bool,
}

impl MutexEntry {
    fn new(attrs: MutexAttrs) -> Self {
        Self {
            owner: None,
            waiters: WaiterList::new(),
            attrs,
            lock_count: 0,
            live_conds: 0,
            retains_cond_binding: false,
        }
    }

    /// Whether a cond is still bound: one lives, or the mutex retains a
    /// destroyed one's binding.
    pub fn has_cond_binding(&self) -> bool {
        self.live_conds > 0 || self.retains_cond_binding
    }

    /// Current owner, or `None` if free.
    pub fn owner(&self) -> Option<PpuThreadId> {
        self.owner
    }

    /// Recursive re-locks beyond the first hold; nonzero only
    /// while owned.
    pub fn lock_count(&self) -> u32 {
        self.lock_count
    }

    /// Read-only view of the waiter list.
    pub fn waiters(&self) -> &WaiterList {
        &self.waiters
    }

    /// Attributes captured at create time.
    pub fn attrs(&self) -> MutexAttrs {
        self.attrs
    }
}

/// Table of heavy mutexes.
#[derive(Debug, Clone)]
pub struct MutexTable {
    entries: LaneMap<u32, MutexEntry>,
    /// See [`Self::recursion_discards_count`].
    recursion_discards_count: u64,
}

impl Default for MutexTable {
    fn default() -> Self {
        Self {
            entries: LaneMap::new(source::MUTEX, u64::from),
            recursion_discards_count: 0,
        }
    }
}

impl LaneValue for MutexEntry {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.owner.is_some()));
        lanes.lane(2, 0, self.owner.map_or(0, |owner| owner.raw()));
        lanes.lane(3, 0, u64::from(self.lock_count));
        lanes.lane(4, 0, u64::from(self.attrs.priority_policy));
        lanes.lane(5, 0, u64::from(self.attrs.recursive));
        lanes.lane(6, 0, u64::from(self.attrs.protocol));
        let next = self.waiters.push_lanes(lanes, 7);
        lanes.lane(next, 0, u64::from(self.attrs.process_shared));
        lanes.lane(next + 1, 0, u64::from(self.live_conds));
        lanes.lane(next + 2, 0, u64::from(self.retains_cond_binding));
    }
}

impl MutexTable {
    /// Construct an empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Counts full releases that discard a nonzero recursive lock count.
    ///
    /// A condition variable wait that parks the caller can cause a full release.
    /// LV2 restores the saved count after the wake reacquires the mutex. CellGov does not, so a
    /// nonzero value means that a guest thread lost its recursion depth.
    /// [`Self::sync_partial`] excludes this diagnostic counter.
    #[inline]
    pub fn recursion_discards_count(&self) -> u64 {
        self.recursion_discards_count
    }

    /// Insert a fresh entry. See [`MutexCreateError`].
    pub fn create_with_id(&mut self, id: u32, attrs: MutexAttrs) -> Result<(), MutexCreateError> {
        if let Some(existing) = self.entries.get(id) {
            debug_assert!(
                false,
                "mutex id {:#x} already present (existing {:?} owner={:?}, new {:?})",
                id, existing.attrs, existing.owner, attrs,
            );
            return Err(MutexCreateError::IdCollision(super::IdCollision { id }));
        }
        self.entries.insert(id, MutexEntry::new(attrs));
        Ok(())
    }

    /// Removes a mutex or returns `None` for an unknown id.
    ///
    /// Call only for a free mutex with an empty waiter list.
    /// If a release build removes an entry with waiters, drain the list and wake each waiter.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if:
    ///
    /// - A thread holds the mutex.
    /// - The waiter list is nonempty.
    pub fn destroy(&mut self, id: u32) -> Option<MutexEntry> {
        let entry = self.entries.remove(id)?;
        debug_assert!(
            entry.owner.is_none(),
            "mutex {:#x} destroyed while held by {:?}",
            id,
            entry.owner,
        );
        debug_assert!(
            entry.waiters.is_empty(),
            "mutex {:#x} destroyed with {} parked waiter(s)",
            id,
            entry.waiters.len(),
        );
        Some(entry)
    }

    /// Removes a mutex after its process exits, or returns `None` for an unknown id.
    ///
    /// Before calling, confirm both conditions:
    ///
    /// - No thread of a live process holds the mutex.
    /// - No thread waits on the mutex.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if the mutex has waiters.
    pub fn destroy_abandoned(&mut self, id: u32) -> Option<MutexEntry> {
        let entry = self.entries.remove(id)?;
        debug_assert!(
            entry.waiters.is_empty(),
            "abandoned mutex {:#x} destroyed with {} parked waiter(s)",
            id,
            entry.waiters.len(),
        );
        Some(entry)
    }

    /// Records a condition variable binding and returns `false` if `id` is unknown.
    ///
    /// If the guest destroys a process-private condition variable on a process-shared mutex,
    /// the mutex retains the binding. The guest can still lock and unlock the mutex.
    /// The retained binding blocks mutex destruction. In every other accepted combination,
    /// destroying the condition variable releases its binding (`lv2_mutex_shared_cond_destroy`).
    pub fn bind_cond(&mut self, id: u32, cond_process_shared: bool) -> bool {
        let Some(mut entry) = self.entries.get_mut(id) else {
            return false;
        };
        entry.live_conds = entry.live_conds.saturating_add(1);
        if entry.attrs.process_shared && !cond_process_shared {
            entry.retains_cond_binding = true;
        }
        true
    }

    /// Record the destroy of a cond created on mutex `id`; `false` if
    /// the id is unknown or no cond is live on it.
    pub fn unbind_cond(&mut self, id: u32) -> bool {
        let Some(mut entry) = self.entries.get_mut(id) else {
            return false;
        };
        let Some(live) = entry.live_conds.checked_sub(1) else {
            return false;
        };
        entry.live_conds = live;
        true
    }

    /// Read-only lookup.
    pub fn lookup(&self, id: u32) -> Option<&MutexEntry> {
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

    /// Tries to acquire the mutex without joining the waiter list.
    /// An owner that tries to lock again receives `Contended`, even on a recursive mutex.
    pub fn try_acquire(&mut self, id: u32, caller: PpuThreadId) -> Option<MutexAcquire> {
        let mut entry = self.entries.get_mut(id)?;
        if entry.owner.is_none() {
            entry.owner = Some(caller);
            Some(MutexAcquire::Acquired)
        } else {
            Some(MutexAcquire::Contended)
        }
    }

    /// Atomic acquire-or-park.
    ///
    /// O(n) scan over the waiter list on the already-parked check.
    pub fn acquire_or_enqueue(&mut self, id: u32, caller: PpuThreadId) -> MutexAcquireOrEnqueue {
        let Some(mut entry) = self.entries.get_mut(id) else {
            return MutexAcquireOrEnqueue::Unknown;
        };
        match entry.owner {
            None => {
                entry.owner = Some(caller);
                MutexAcquireOrEnqueue::Acquired
            }
            Some(owner) if owner == caller => {
                if entry.attrs.recursive {
                    // The syscall reports `EKRESOURCE` if the count overflows.
                    match entry.lock_count.checked_add(1) {
                        Some(next) => {
                            entry.lock_count = next;
                            MutexAcquireOrEnqueue::Recursed
                        }
                        None => MutexAcquireOrEnqueue::CountSaturated,
                    }
                } else {
                    MutexAcquireOrEnqueue::WouldDeadlock
                }
            }
            Some(_) => {
                if entry.waiters.contains(caller) {
                    return MutexAcquireOrEnqueue::WouldDeadlock;
                }
                if entry.waiters.enqueue(caller).is_err() {
                    debug_assert!(
                        false,
                        "contains guard broken for mutex {id:#x} caller {caller:?}"
                    );
                }
                MutexAcquireOrEnqueue::Enqueued
            }
        }
    }

    /// Enqueue `waiter` on the mutex's waiter list.
    ///
    /// # Errors
    /// - [`MutexEnqueueError::UnknownId`] if `id` is absent.
    /// - [`MutexEnqueueError::WaiterIsOwner`] if `waiter` holds
    ///   the mutex.
    /// - [`MutexEnqueueError::DuplicateWaiter`] if `waiter` is
    ///   already parked.
    pub fn enqueue_waiter(
        &mut self,
        id: u32,
        waiter: PpuThreadId,
    ) -> Result<(), MutexEnqueueError> {
        let mut entry = self
            .entries
            .get_mut(id)
            .ok_or(MutexEnqueueError::UnknownId)?;
        if entry.owner == Some(waiter) {
            return Err(MutexEnqueueError::WaiterIsOwner);
        }
        if entry.waiters.enqueue(waiter).is_err() {
            return Err(MutexEnqueueError::DuplicateWaiter);
        }
        Ok(())
    }

    /// Remove `waiter` from the waiter list without granting
    /// ownership; `false` if the id is unknown or the thread is not
    /// parked. Timeout-expiry cancel; order-preserving for the rest.
    pub fn remove_waiter(&mut self, id: u32, waiter: PpuThreadId) -> bool {
        let Some(mut entry) = self.entries.get_mut(id) else {
            return false;
        };
        entry.waiters.remove(waiter)
    }

    /// Removes process-exit waiters and returns `(id, thread)` pairs in table order.
    /// Each mutex keeps its owner and the order of its remaining waiters.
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

    /// Lists mutexes owned by `threads` in table order for the process-exit report.
    pub fn ids_owned_by(&self, threads: &std::collections::BTreeSet<PpuThreadId>) -> Vec<u32> {
        self.entries
            .iter()
            .filter(|(_, e)| e.owner.is_some_and(|o| threads.contains(&o)))
            .map(|(id, _)| id)
            .collect()
    }

    /// Consumes one recursive hold. The owner keeps the mutex, and waiters remain parked.
    /// Returns `true` if both conditions hold:
    ///
    /// - `caller` owns the mutex.
    /// - The recursive count exceeds zero.
    pub fn unlock_decrement(&mut self, id: u32, caller: PpuThreadId) -> bool {
        let Some(mut entry) = self.entries.get_mut(id) else {
            return false;
        };
        if entry.owner != Some(caller) || entry.lock_count == 0 {
            return false;
        }
        entry.lock_count -= 1;
        true
    }

    /// Release on behalf of `caller`.
    pub fn release_and_wake_next(&mut self, id: u32, caller: PpuThreadId) -> MutexRelease {
        let Some(mut entry) = self.entries.get_mut(id) else {
            return MutexRelease::Unknown;
        };
        if entry.owner != Some(caller) {
            return MutexRelease::NotOwner;
        }
        if entry.lock_count != 0 {
            self.recursion_discards_count = self.recursion_discards_count.wrapping_add(1);
        }
        entry.lock_count = 0;
        match entry.waiters.dequeue_one() {
            Some(new_owner) => {
                entry.owner = Some(new_owner);
                MutexRelease::Transferred { new_owner }
            }
            None => {
                entry.owner = None;
                MutexRelease::Freed
            }
        }
    }

    /// Test-only override to reach the count-saturation path
    /// without `u32::MAX` re-locks.
    #[cfg(test)]
    pub(crate) fn set_lock_count_for_test(&mut self, id: u32, count: u32) {
        self.entries
            .get_mut(id)
            .expect("test mutex id must exist")
            .lock_count = count;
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
#[path = "tests/mutex_tests.rs"]
mod tests;
