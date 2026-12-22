//! Selects a runnable unit from deterministic scheduler and registry state.

use crate::registry::UnitRegistry;
use cellgov_event::UnitId;
use cellgov_exec::{UnitStatus, YieldReason};

/// Pluggable scheduling policy.
pub trait Scheduler {
    /// Select the next runnable unit, or `None` if none is runnable.
    ///
    /// May mutate scheduler-internal state; must not mutate the registry.
    /// Must be a deterministic function of scheduler state plus the
    /// sequence of registry-status snapshots observed.
    fn select_next(&mut self, registry: &UnitRegistry) -> Option<UnitId>;

    /// Notify the scheduler that the just-completed step ended with
    /// `yield_reason` on `unit`. `woke_others` is `true` iff the
    /// step's dispatch transitioned at least one other unit into
    /// `Runnable`. `holds_critical_section` is `true` iff `unit`
    /// owns at least one lwmutex (or analogous primitive) at the
    /// end of the step. Default: ignored. Implementations that want
    /// time-slice-style stickiness use this hook.
    fn notify_yielded(
        &mut self,
        _unit: UnitId,
        _yield_reason: YieldReason,
        _woke_others: bool,
        _holds_critical_section: bool,
    ) {
    }
}

/// Chooses the next runnable unit by ascending ID and wraps at the end.
///
/// A runnable previous unit can run again after a syscall that wakes no
/// other unit, or while it holds an lwmutex and its yield preserves the
/// critical section. A starvation guard limits repeats.
/// The scan relies on ascending registry iteration and stable unit IDs.
#[derive(Debug, Default)]
pub struct RoundRobinScheduler {
    /// Cursor: id of the most recently selected unit; `None` at start.
    last_scheduled: Option<UnitId>,
    /// Set when the previous step yielded on `Syscall` without waking
    /// any other unit; cleared otherwise.
    sticky: bool,
    /// Consecutive sticky yields. Forces a rotation when it crosses
    /// the starvation guard threshold.
    sticky_streak: u32,
}

impl RoundRobinScheduler {
    /// Forces rotation after this many consecutive sticky-eligible
    /// yields; starvation guard.
    ///
    /// A thread that holds an lwmutex and issues only syscalls that wake
    /// nobody thus cannot starve its peers. The limit is 8 times the
    /// longest printf critical section that a CPU test program measured.
    const STICKY_STREAK_LIMIT: u32 = 64;

    /// Construct a fresh scheduler.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Id of the most recently selected unit, if any.
    ///
    /// Only meaningful while the registry's id-stability contract
    /// holds; unit removal would leave the cursor dangling. The
    /// disappearance case is debug-asserted on the next `select_next`;
    /// id recycling is not detected at this layer.
    #[inline]
    pub fn last_scheduled(&self) -> Option<UnitId> {
        self.last_scheduled
    }

    /// Record that `unit` was selected on this scheduler's behalf by a
    /// wrapping policy, so the rotation resumes after the unit that
    /// actually ran rather than after the last unit this scheduler
    /// picked itself.
    #[inline]
    pub fn note_selected(&mut self, unit: UnitId) {
        self.last_scheduled = Some(unit);
    }
}

impl Scheduler for RoundRobinScheduler {
    fn select_next(&mut self, registry: &UnitRegistry) -> Option<UnitId> {
        if registry.is_empty() {
            return None;
        }
        if let Some(c) = self.last_scheduled {
            debug_assert!(
                registry.get(c).is_some(),
                "scheduler cursor {c:?} names an id not present in the registry \
                 (does not detect id recycling, only disappearance)"
            );
        }
        let cursor = self.last_scheduled;
        let mut prior = None;
        let mut first = None;
        let mut after_cursor = None;
        let mut cursor_runnable = false;
        let mut runnable_count = 0usize;
        for (id, _) in registry.iter() {
            if let Some(previous) = prior {
                debug_assert!(
                    previous < id,
                    "scheduler registry iteration is not ascending"
                );
            }
            prior = Some(id);
            if registry.effective_status(id) != Some(UnitStatus::Runnable) {
                continue;
            }
            runnable_count += 1;
            first.get_or_insert(id);
            if Some(id) == cursor {
                cursor_runnable = true;
            }
            if cursor.is_some_and(|c| id > c) && after_cursor.is_none() {
                after_cursor = Some(id);
            }
        }
        debug_assert!(
            runnable_count < 65_536,
            "scheduler runnable count exceeded 65536; registry is likely broken"
        );

        let chosen = match (cursor, first) {
            (_, None) => None,
            (Some(c), _) if self.sticky && cursor_runnable => Some(c),
            (_, Some(first)) => after_cursor.or(Some(first)),
        };

        if let Some(id) = chosen {
            self.last_scheduled = Some(id);
        }
        chosen
    }

    fn notify_yielded(
        &mut self,
        _unit: UnitId,
        yield_reason: YieldReason,
        woke_others: bool,
        holds_critical_section: bool,
    ) {
        let in_critical = holds_critical_section && !yield_reason.breaks_critical_section();
        let non_waking_syscall = matches!(yield_reason, YieldReason::Syscall) && !woke_others;
        let want_sticky = in_critical || non_waking_syscall;
        if want_sticky {
            self.sticky_streak = self.sticky_streak.saturating_add(1);
            self.sticky = self.sticky_streak < Self::STICKY_STREAK_LIMIT;
        } else {
            self.sticky_streak = 0;
            self.sticky = false;
        }
    }
}

/// Selects the runnable unit whose own clock is lowest; a tie goes to the
/// lower id.
///
/// Each unit keeps its own clock, so this is conservative bounded-lag
/// simulation on one host thread: no unit runs ahead of the slowest
/// runnable one by more than one step [Lubachevsky1989 p:112]. The tie
/// rule keeps the order a function of guest state [Olszewski2009 p:100].
#[derive(Debug, Default)]
pub struct LowestClockScheduler;

impl LowestClockScheduler {
    /// Construct the scheduler.
    #[inline]
    pub fn new() -> Self {
        Self
    }
}

impl Scheduler for LowestClockScheduler {
    fn select_next(&mut self, registry: &UnitRegistry) -> Option<UnitId> {
        registry.lowest_runnable().map(|(_, id)| id)
    }
}

#[cfg(test)]
#[path = "tests/scheduler_tests.rs"]
mod tests;
