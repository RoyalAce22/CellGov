//! Table of PPU threads owned by the LV2 host.

use super::block_reason::block_reason_payload;
use super::id::{PpuThreadId, PpuThreadIdAllocator};
use super::thread::{AddJoinWaiter, PpuThread, PpuThreadAttrs, PpuThreadState, StartThread};
use cellgov_event::UnitId;
use cellgov_mem::lanes::{self, source, LaneEntryMut, LaneMap, LaneValue, ObjectLanes};

impl LaneValue for PpuThread {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.unit_id.raw());
        let (state, reason) = match &self.state {
            PpuThreadState::Runnable => (1, None),
            PpuThreadState::Blocked(reason) => (2, Some(reason)),
            PpuThreadState::Finished => (3, None),
        };
        lanes.lane(2, 0, state);
        if let Some(reason) = reason {
            lanes.lane(3, 0, u64::from(reason.stable_tag()));
            let payload = block_reason_payload(reason);
            for (i, chunk) in payload.as_chunks::<8>().0.iter().enumerate() {
                let mut word = [0u8; 8];
                word.copy_from_slice(chunk);
                lanes.lane(4, i as u64, u64::from_le_bytes(word));
            }
        }
        let a = &self.attrs;
        lanes.lane(5, 0, a.entry);
        lanes.lane(6, 0, a.arg);
        lanes.lane(7, 0, u64::from(a.stack_base));
        lanes.lane(8, 0, u64::from(a.stack_size));
        lanes.lane(9, 0, u64::from(a.priority));
        lanes.lane(10, 0, u64::from(a.tls_base));
        lanes.lane(11, 0, u64::from(self.exit_value.is_some()));
        lanes.lane(12, 0, self.exit_value.unwrap_or(0));
        lanes.lane(13, 0, self.join_waiters.len() as u64);
        for (slot, waiter) in self.join_waiters.iter().enumerate() {
            lanes.lane(14, slot as u64, waiter.raw());
        }
        if !self.started {
            lanes.lane(15, 0, 1);
        }
        if !self.joinable {
            lanes.lane(16, 0, 1);
        }
    }
}

impl LaneValue for PpuThreadId {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.raw());
    }
}

/// Table of PPU threads; lookup by `PpuThreadId` (guest-facing)
/// or `UnitId` (runtime).
#[derive(Debug, Clone)]
pub struct PpuThreadTable {
    allocator: PpuThreadIdAllocator,
    threads: LaneMap<PpuThreadId, PpuThread>,
    unit_to_thread: LaneMap<UnitId, PpuThreadId>,
}

impl Default for PpuThreadTable {
    fn default() -> Self {
        Self {
            allocator: PpuThreadIdAllocator::new(),
            threads: LaneMap::new(source::PPU_THREAD, PpuThreadId::raw),
            unit_to_thread: LaneMap::new(source::PPU_THREAD_UNIT, UnitId::raw),
        }
    }
}

impl PpuThreadTable {
    /// Construct an empty table.
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert the primary thread; must be called exactly once at
    /// host construction, before any `create`.
    ///
    /// # Panics
    /// - If a primary thread has already been inserted.
    /// - If `create` has already run.
    /// - Debug-only if `unit_id` already maps to another thread.
    pub fn insert_primary(&mut self, unit_id: UnitId, attrs: PpuThreadAttrs) {
        assert!(
            !self.threads.contains_key(PpuThreadId::PRIMARY),
            "primary thread already inserted",
        );
        assert!(
            self.threads.is_empty(),
            "insert_primary called after create; table has {} non-primary entries",
            self.threads.len(),
        );
        debug_assert!(
            !self.unit_to_thread.contains_key(unit_id),
            "insert_primary: UnitId {unit_id:?} already mapped to another thread",
        );
        let thread = PpuThread {
            id: PpuThreadId::PRIMARY,
            unit_id,
            state: PpuThreadState::Runnable,
            attrs,
            exit_value: None,
            join_waiters: Vec::new(),
            started: true,
            joinable: true,
        };
        self.threads.insert(PpuThreadId::PRIMARY, thread);
        self.unit_to_thread.insert(unit_id, PpuThreadId::PRIMARY);
    }

    /// Create a started child thread, a spawned process's primary,
    /// and record its attributes; `None` if the id space is exhausted.
    ///
    /// # Panics
    /// Debug-only if `unit_id` already maps to another thread.
    pub fn create(&mut self, unit_id: UnitId, attrs: PpuThreadAttrs) -> Option<PpuThreadId> {
        self.insert_child(unit_id, attrs, true, true)
    }

    /// Create a thread that does not run until [`Self::start`] names
    /// it, as `sys_ppu_thread_create` makes one, joinable or not;
    /// `None` if the id space is exhausted.
    ///
    /// # Panics
    /// Debug-only if `unit_id` already maps to another thread.
    pub fn create_unstarted(
        &mut self,
        unit_id: UnitId,
        attrs: PpuThreadAttrs,
        joinable: bool,
    ) -> Option<PpuThreadId> {
        self.insert_child(unit_id, attrs, false, joinable)
    }

    fn insert_child(
        &mut self,
        unit_id: UnitId,
        attrs: PpuThreadAttrs,
        started: bool,
        joinable: bool,
    ) -> Option<PpuThreadId> {
        debug_assert!(
            !self.unit_to_thread.contains_key(unit_id),
            "create: UnitId {unit_id:?} already mapped to another thread",
        );
        let id = self.allocator.allocate()?;
        let thread = PpuThread {
            id,
            unit_id,
            state: PpuThreadState::Runnable,
            attrs,
            exit_value: None,
            join_waiters: Vec::new(),
            started,
            joinable,
        };
        self.threads.insert(id, thread);
        self.unit_to_thread.insert(unit_id, id);
        Some(id)
    }

    /// Start a thread from [`Self::create_unstarted`] at most once.
    /// If a thread already started and still has a table entry, returns [`StartThread::AlreadyStarted`] even after exit.
    ///
    /// Facts: `lv2.ppu_thread.start_twice_running`, `lv2.ppu_thread.start_twice_finished`.
    pub fn start(&mut self, id: PpuThreadId) -> StartThread {
        let Some(mut thread) = self.threads.get_mut(id) else {
            return StartThread::UnknownTarget;
        };
        if thread.started {
            return StartThread::AlreadyStarted;
        }
        thread.started = true;
        StartThread::Started(thread.unit_id)
    }

    /// Alias a transient PPU unit to an existing thread.
    ///
    /// The bootstrap loop uses this alias to attribute a PRX `module_start` syscall to the primary thread.
    ///
    /// # Errors
    ///
    /// Returns `false` in either case:
    ///
    /// - `existing` names no thread.
    /// - `unit_id` already maps to a thread.
    pub fn alias_unit(&mut self, unit_id: UnitId, existing: PpuThreadId) -> bool {
        if !self.threads.contains_key(existing) {
            return false;
        }
        if self.unit_to_thread.contains_key(unit_id) {
            return false;
        }
        self.unit_to_thread.insert(unit_id, existing);
        true
    }

    /// Remove the alias from [`Self::alias_unit`] after the transient unit retires.
    ///
    /// Lookups by the retired unit fail. See [`Self::running_unit`] for later wake routing.
    pub fn drop_alias(&mut self, unit_id: UnitId) -> bool {
        self.unit_to_thread.remove(unit_id).is_some()
    }

    /// Look up a thread by id.
    pub fn get(&self, id: PpuThreadId) -> Option<&PpuThread> {
        self.threads.get(id)
    }

    /// Mutably look up a thread by id.
    pub fn get_mut(&mut self, id: PpuThreadId) -> Option<LaneEntryMut<'_, PpuThreadId, PpuThread>> {
        self.threads.get_mut(id)
    }

    /// Look up a thread by its runtime unit id.
    pub fn get_by_unit(&self, unit_id: UnitId) -> Option<&PpuThread> {
        self.unit_to_thread
            .get(unit_id)
            .and_then(|id| self.threads.get(*id))
    }

    /// Mutably look up a thread by its runtime unit id.
    pub fn get_by_unit_mut(
        &mut self,
        unit_id: UnitId,
    ) -> Option<LaneEntryMut<'_, PpuThreadId, PpuThread>> {
        let id = *self.unit_to_thread.get(unit_id)?;
        self.threads.get_mut(id)
    }

    /// Return the unit that should receive a wake for thread `id`.
    ///
    /// The thread's own unit receives wakes when the thread has no alias.
    /// Otherwise, the alias with the highest `UnitId` receives wakes because IDs follow registration order.
    pub fn running_unit(&self, id: PpuThreadId) -> Option<UnitId> {
        let thread = self.threads.get(id)?;
        let alias = self
            .unit_to_thread
            .iter()
            .filter(|&(unit, aliased)| *aliased == id && unit != thread.unit_id)
            .map(|(unit, _)| unit)
            .next_back();
        Some(alias.unwrap_or(thread.unit_id))
    }

    /// Translate a runtime unit id to its guest thread id.
    pub fn thread_id_for_unit(&self, unit_id: UnitId) -> Option<PpuThreadId> {
        self.unit_to_thread.get(unit_id).copied()
    }

    /// Remove matching join waiters and return `(target, waiter)` pairs.
    ///
    /// Pairs follow ascending target ID, then waiter arrival order for each target.
    /// This removes join records and leaves pending responses and wakeups
    /// to the caller.
    /// At process exit the runtime retires those waiters.
    pub fn purge_join_waiters_of(
        &mut self,
        threads: &std::collections::BTreeSet<PpuThreadId>,
    ) -> Vec<(PpuThreadId, PpuThreadId)> {
        let mut removed = Vec::new();
        self.threads.for_each_mut(|target, thread| {
            thread.join_waiters.retain(|&waiter| {
                if threads.contains(&waiter) {
                    removed.push((target, waiter));
                    false
                } else {
                    true
                }
            });
        });
        removed
    }

    /// Finish a thread and return its join waiters.
    ///
    /// The caller clears each returned waiter's block state and makes it runnable.
    /// The table removes a non-joinable thread on exit.
    /// If the table has no entry for `id`, the method returns an empty list.
    /// In release builds, it also returns an empty list for a duplicate finish.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if the thread is already finished.
    ///
    /// Facts: `lv2.ppu_thread.detached_join_after_exit`, `lv2.ppu_thread.detached_priority_after_exit`, `lv2.ppu_thread.detached_start_after_exit`.
    pub fn mark_finished(&mut self, id: PpuThreadId, exit_value: u64) -> Vec<PpuThreadId> {
        let Some(mut thread) = self.threads.get_mut(id) else {
            return Vec::new();
        };
        debug_assert!(
            thread.state.is_alive(),
            "mark_finished on {id:?} which is already {:?}",
            thread.state,
        );
        // Preserve the original exit value on a duplicate finish in release builds.
        if !thread.state.is_alive() {
            return Vec::new();
        }
        thread.state = PpuThreadState::Finished;
        thread.exit_value = Some(exit_value);
        let waiters = std::mem::take(&mut thread.join_waiters);
        let collected = !thread.joinable;
        drop(thread);
        if collected {
            self.threads.remove(id);
        }
        waiters
    }

    /// Remove a finished thread from the table after a join collects it.
    ///
    /// Facts: `lv2.ppu_thread.join_twice`.
    pub fn reap(&mut self, id: PpuThreadId) -> bool {
        if !self.threads.get(id).is_some_and(|t| t.state.is_finished()) {
            return false;
        }
        self.threads.remove(id).is_some()
    }

    /// Destructively take the joiner list without changing
    /// thread state.
    pub fn take_join_waiters(&mut self, id: PpuThreadId) -> Vec<PpuThreadId> {
        match self.threads.get_mut(id) {
            Some(mut t) => std::mem::take(&mut t.join_waiters),
            None => Vec::new(),
        }
    }

    /// Append a waiter to the target's join list; the returned
    /// [`AddJoinWaiter`] variant names the exact outcome so
    /// callers can route each case to the right errno.
    pub fn add_join_waiter(&mut self, target: PpuThreadId, waiter: PpuThreadId) -> AddJoinWaiter {
        if target == waiter {
            return AddJoinWaiter::SelfJoin;
        }
        let Some(mut t) = self.threads.get_mut(target) else {
            return AddJoinWaiter::UnknownTarget;
        };
        match t.state {
            PpuThreadState::Finished => AddJoinWaiter::TargetAlreadyFinished,
            PpuThreadState::Runnable | PpuThreadState::Blocked(_) if !t.joinable => {
                AddJoinWaiter::TargetNotJoinable
            }
            PpuThreadState::Runnable | PpuThreadState::Blocked(_) => {
                t.join_waiters.push(waiter);
                AddJoinWaiter::Parked
            }
        }
    }

    /// Make a thread not joinable, so its exit collects it; `true` if
    /// the target exists.
    pub fn detach(&mut self, id: PpuThreadId) -> bool {
        match self.threads.get_mut(id) {
            Some(mut t) => {
                t.joinable = false;
                true
            }
            None => false,
        }
    }

    /// Number of threads, including finished threads no join collected.
    pub fn len(&self) -> usize {
        self.threads.len()
    }

    /// Whether the table is empty.
    pub fn is_empty(&self) -> bool {
        self.threads.is_empty()
    }

    /// Iterate all thread ids in ascending order.
    pub fn iter_ids(&self) -> impl Iterator<Item = PpuThreadId> + '_ {
        self.threads.keys()
    }

    /// The `(base, size)` stack of every thread the table holds, in
    /// thread-id order. A thread leaves the table when the kernel
    /// collects it, so this is the set of stacks still in use.
    pub fn stacks(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.threads.iter().map(|(_, thread)| {
            (
                u64::from(thread.attrs.stack_base),
                u64::from(thread.attrs.stack_size),
            )
        })
    }

    /// Whether any thread whose low-32-bit id matches `raw_low32` is
    /// still alive. The user-space owner field of `sys_lwmutex_t` only
    /// stores the low 32 bits of the kernel `PpuThreadId`, so the HLE
    /// lwmutex fast-path cannot distinguish between two threads whose
    /// ids share a low-32-bit prefix; in practice every allocated
    /// thread id we hand out has a unique low-32 chunk, so this match
    /// is exact.
    ///
    /// Returns `true` if there is no thread with that id (the owner
    /// field carries a stale id from a thread that was never seeded
    /// here, which we treat as alive to keep the contention path).
    pub fn is_owner_alive(&self, raw_low32: u32) -> bool {
        let Some((_, thread)) = self
            .threads
            .iter()
            .find(|(id, _)| (id.raw() as u32) == raw_low32)
        else {
            return true;
        };
        thread.state.is_alive()
    }

    /// The table's partial of the sync-state sum: the threads, the unit
    /// bindings and the id allocator's cursor.
    pub fn sync_partial(&self) -> u128 {
        self.threads
            .partial()
            .wrapping_add(self.unit_to_thread.partial())
            .wrapping_add(self.allocator_term())
    }

    /// [`Self::sync_partial`] computed from every entry.
    pub fn sync_partial_from_scratch(&self) -> u128 {
        self.threads
            .partial_from_scratch()
            .wrapping_add(self.unit_to_thread.partial_from_scratch())
            .wrapping_add(self.allocator_term())
    }

    fn allocator_term(&self) -> u128 {
        lanes::value_term(source::PPU_THREAD_IDS, 0, &self.allocator)
    }
}

#[cfg(test)]
#[path = "tests/table_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/running_unit_tests.rs"]
mod running_unit_tests;
