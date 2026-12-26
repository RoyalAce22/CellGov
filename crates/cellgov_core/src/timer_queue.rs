//! Queues guest-tick deadlines for parked units.
//!
//! Equal deadlines fire in registration order. Cancel a deadline when its
//! unit wakes early.

use cellgov_event::UnitId;
use cellgov_lv2::Lv2BlockReason;
use cellgov_mem::lanes::{source, LaneMap, LaneValue, ObjectLanes};
use cellgov_time::GuestTicks;
use std::collections::BTreeMap;

/// What to do with a unit when its deadline arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerWakeKind {
    /// `sys_timer_usleep` / `sys_timer_sleep`: wake with r3 = 0.
    Sleep,
    /// Timed sync-primitive wait: expire via `Lv2Host::expire_wait`,
    /// which unqueues the waiter and stages `CELL_ETIMEDOUT`.
    SyncWait(Lv2BlockReason),
    /// A unit's channel stall that an event of its own clock ends, as
    /// the SPU decrementer's zero crossing ends a wait on Tm: make the
    /// unit runnable when it still waits on an event.
    UnitEvent,
    /// A PPE hardware thread that lv1 paused in mode 0, whose decrementer
    /// reaches 0: CellGov's hypervisor ends the pause when it still holds
    /// the thread paused.
    Decrementer,
}

/// A registered wake: the parked unit and its expiry action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimerWake {
    /// The parked unit to wake.
    pub unit: UnitId,
    /// Expiry action applied at fire time.
    pub kind: TimerWakeKind,
}

/// A wake that [`TimerWakeQueue::pop_due_keyed`] popped, with its queue
/// key.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DueWake {
    key: (GuestTicks, u64),
    /// The popped wake.
    pub(crate) wake: TimerWake,
}

/// Debug-only runaway guard mirroring the syscall-response table's cap.
const MAX_TIMER_WAKES: usize = 65_536;

/// A queued wake with its deadline, which is also the first half of its
/// key.
#[derive(Debug, Clone, Copy)]
struct Queued {
    deadline: GuestTicks,
    wake: TimerWake,
}

/// Lane fields of one wake:
///
/// 1. the deadline
/// 2. the unit
/// 3. the kind: 1 for a sleep, 2 for a sync wait, 3 for a unit event, 4
///    for a decrementer
/// 4. and up: the block reason of a sync wait
impl LaneValue for Queued {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.deadline.raw());
        lanes.lane(2, 0, self.wake.unit.raw());
        match self.wake.kind {
            TimerWakeKind::Sleep => lanes.lane(3, 0, 1),
            TimerWakeKind::SyncWait(reason) => {
                lanes.lane(3, 0, 2);
                reason.push_lanes(lanes, 4);
            }
            TimerWakeKind::UnitEvent => lanes.lane(3, 0, 3),
            TimerWakeKind::Decrementer => lanes.lane(3, 0, 4),
        }
    }
}

/// Deterministic priority queue of pending timer wakes.
///
/// At most one live entry per unit: a unit is blocked on at most one
/// wait at a time, so a second insert before a cancel is an upstream
/// wake-path bug. Participates in the runtime's `sync_state_hash`.
#[derive(Debug, Clone)]
pub struct TimerWakeQueue {
    entries: LaneMap<(GuestTicks, u64), Queued>,
    /// Reverse index for O(log n) cancel on early wake.
    by_unit: BTreeMap<UnitId, (GuestTicks, u64)>,
    next_seq: u64,
    /// Release-mode displacement count; not part of the sync-state hash.
    displacement_count: usize,
}

impl Default for TimerWakeQueue {
    fn default() -> Self {
        Self {
            entries: LaneMap::new(source::TIMER_WAKE, |(_, seq)| seq),
            by_unit: BTreeMap::new(),
            next_seq: 0,
            displacement_count: 0,
        }
    }
}

impl TimerWakeQueue {
    /// Construct an empty queue.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of pending wakes.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the queue holds any pending wakes.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Whether `unit` has a pending wake.
    pub fn contains(&self, unit: UnitId) -> bool {
        self.by_unit.contains_key(&unit)
    }

    /// Register a wake for `unit` at `deadline` and return the entry it
    /// displaced.
    ///
    /// A returned entry is an upstream wake-path bug. The caller
    /// records the invariant break; the queue only counts it.
    ///
    /// # Panics
    ///
    /// Debug builds panic when `unit` already has a pending wake.
    /// Release builds bump [`Self::displacement_count`], cancel the
    /// prior entry, and register the new one.
    pub fn insert(
        &mut self,
        deadline: GuestTicks,
        unit: UnitId,
        kind: TimerWakeKind,
    ) -> Option<TimerWake> {
        debug_assert!(
            !self.by_unit.contains_key(&unit),
            "TimerWakeQueue::insert: unit {unit:?} already has a pending wake; \
             the wake path that resolved its previous wait failed to cancel."
        );
        debug_assert!(
            self.entries.len() < MAX_TIMER_WAKES,
            "TimerWakeQueue::insert: pending-wake count exceeded {MAX_TIMER_WAKES}; \
             fire or cancel path is likely not running"
        );
        let mut displaced = None;
        if let Some(prior_key) = self.by_unit.remove(&unit) {
            displaced = self.entries.remove(prior_key).map(|q| q.wake);
            self.displacement_count = self.displacement_count.saturating_add(1);
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        self.entries.insert(
            (deadline, seq),
            Queued {
                deadline,
                wake: TimerWake { unit, kind },
            },
        );
        self.by_unit.insert(unit, (deadline, seq));
        displaced
    }

    /// Total release-mode displacements observed by [`Self::insert`].
    pub fn displacement_count(&self) -> usize {
        self.displacement_count
    }

    /// Removes `unit`'s pending wake and returns whether one existed.
    pub fn cancel(&mut self, unit: UnitId) -> bool {
        match self.by_unit.remove(&unit) {
            Some(key) => {
                let removed = self.entries.remove(key);
                debug_assert!(
                    removed.is_some(),
                    "TimerWakeQueue::cancel: by_unit index pointed at a missing entry \
                     for {unit:?}; the two maps diverged"
                );
                true
            }
            None => false,
        }
    }

    /// Remove `unit`'s pending [`TimerWakeKind::UnitEvent`] wake.
    /// Returns whether one existed. A wake of another kind stays.
    ///
    /// The runtime calls it as the unit runs: whatever ended the stall,
    /// the deadline has nothing left to wake.
    pub fn cancel_unit_event(&mut self, unit: UnitId) -> bool {
        let is_unit_event = self
            .by_unit
            .get(&unit)
            .and_then(|&key| self.entries.get(key))
            .is_some_and(|queued| queued.wake.kind == TimerWakeKind::UnitEvent);
        is_unit_event && self.cancel(unit)
    }

    /// Whether `unit` has a pending [`TimerWakeKind::Decrementer`] wake with
    /// `deadline <= now`.
    pub(crate) fn decrementer_is_due(&self, unit: UnitId, now: GuestTicks) -> bool {
        self.by_unit
            .get(&unit)
            .filter(|&&(deadline, _)| deadline <= now)
            .and_then(|&key| self.entries.get(key))
            .is_some_and(|queued| queued.wake.kind == TimerWakeKind::Decrementer)
    }

    /// Earliest pending deadline, if any.
    pub fn peek_deadline(&self) -> Option<GuestTicks> {
        self.entries.first().map(|((deadline, _), _)| deadline)
    }

    /// Whether each pending wake is a [`TimerWakeKind::Decrementer`] wake.
    /// An empty queue holds only such wakes.
    pub(crate) fn holds_only_decrementers(&self) -> bool {
        self.entries
            .iter()
            .all(|(_, queued)| queued.wake.kind == TimerWakeKind::Decrementer)
    }

    /// Drain every wake with `deadline <= now`, in `(deadline,
    /// sequence)` order.
    pub fn pop_due(&mut self, now: GuestTicks) -> Vec<TimerWake> {
        self.pop_due_keyed(now)
            .into_iter()
            .map(|due| due.wake)
            .collect()
    }

    /// [`Self::pop_due`] with the queue key of each wake, so that
    /// [`Self::restore`] can put an unrun wake back in its place.
    pub(crate) fn pop_due_keyed(&mut self, now: GuestTicks) -> Vec<DueWake> {
        let mut due = Vec::new();
        while self
            .entries
            .first()
            .is_some_and(|((deadline, _), _)| deadline <= now)
        {
            if let Some((key, queued)) = self.entries.pop_first() {
                due.push(DueWake {
                    key,
                    wake: queued.wake,
                });
            }
        }
        for popped in &due {
            let removed = self.by_unit.remove(&popped.wake.unit);
            debug_assert!(
                removed.is_some(),
                "TimerWakeQueue::pop_due: no by_unit index for popped {:?}; \
                 the two maps diverged",
                popped.wake.unit
            );
        }
        due
    }

    /// Put each wake of `unrun` back under the key it was popped with.
    ///
    /// Each restored wake takes back its place in the queue's order and
    /// its term of the sync-state partial. A unit that holds a newer live
    /// wake keeps that wake, and its popped wake is dropped.
    ///
    /// # Panics
    ///
    /// Debug builds panic when a unit of `unrun` holds a live wake.
    pub(crate) fn restore(&mut self, unrun: impl IntoIterator<Item = DueWake>) {
        for DueWake { key, wake } in unrun {
            debug_assert!(
                !self.by_unit.contains_key(&wake.unit),
                "TimerWakeQueue::restore: unit {:?} holds a live wake beside its unrun one",
                wake.unit
            );
            if self.by_unit.contains_key(&wake.unit) {
                continue;
            }
            self.entries.insert(
                key,
                Queued {
                    deadline: key.0,
                    wake,
                },
            );
            self.by_unit.insert(wake.unit, key);
        }
    }

    /// The queue's partial of the sync-state sum, with the sequence
    /// number of each pending wake as its object.
    #[inline]
    pub fn sync_partial(&self) -> u128 {
        self.entries.partial()
    }

    /// [`Self::sync_partial`] computed from every entry.
    pub fn sync_partial_from_scratch(&self) -> u128 {
        self.entries.partial_from_scratch()
    }
}

#[cfg(test)]
#[path = "tests/timer_queue_tests.rs"]
mod tests;

/// A debug build panics in `insert` before a displacement can return
/// anything.
#[cfg(all(test, not(debug_assertions)))]
#[path = "tests/timer_queue_displacement_tests.rs"]
mod displacement_tests;
