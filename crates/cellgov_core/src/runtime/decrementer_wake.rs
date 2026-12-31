//! Schedules decrementer wakes for PPE threads paused in lv1 mode 0.
//!
//! A nonpositive decrementer is already due. If all units are blocked,
//! the runtime can advance guest time to the next deadline.

use cellgov_event::UnitId;
use cellgov_lv1::{DecrementerWake, HypercallAnswer, InterruptChange, PausedThread, StateChange};

use crate::runtime::hypercall::saved_msrs;
use crate::runtime::Runtime;
use crate::timer_queue::TimerWakeKind;

impl Runtime {
    /// Queues the decrementer wake of `unit`, which `answer` paused, when
    /// lv1's wake flag lets the decrementer end the pause.
    ///
    /// The decrementer reads at the later of the runtime's time and the
    /// unit's clock, and at the run's time base. A unit that gives no
    /// decrementer queues no wake.
    pub(in crate::runtime) fn queue_decrementer_wake(
        &mut self,
        unit: UnitId,
        answer: &HypercallAnswer,
    ) {
        if !answer.changes.iter().any(pauses_with_decrementer_wake) {
            return;
        }
        let at = self.time.max(self.registry.clock(unit));
        let Some(deadline) = self
            .registry
            .get(unit)
            .and_then(|u| u.decrementer_zero(at, self.time_base))
        else {
            return;
        };
        let displaced = self
            .timer_wakes
            .insert(deadline, unit, TimerWakeKind::Decrementer);
        if let Some(prior) = displaced {
            self.lv2_host.log_invariant_break(
                "dispatch.hypervisor_decrementer_wake_displaced",
                format_args!(
                    "{unit:?} paused with {prior:?} still live, so the wake that ended its \
                     previous wait failed to cancel the deadline"
                ),
            );
        }
    }

    /// Ends the pause of `unit` at its decrementer deadline, and returns
    /// whether the unit runs again. `other_due` tells whether a wake of
    /// another kind is due at this tick and did not fire yet.
    ///
    /// The unit stays parked in these cases:
    /// - the unit runs no PPE hardware thread with supervisor registers;
    /// - the hypervisor holds the thread in no pause that its decrementer
    ///   ends;
    /// - the hypervisor refuses the return. It keeps the refusal, and the
    ///   next step stops the run with it.
    pub(super) fn wake_on_decrementer(&mut self, unit: UnitId, other_due: bool) -> bool {
        let nothing_else_left = !other_due && self.only_decrementers_left();
        let Some(registered) = self.registry.get(unit) else {
            return false;
        };
        let (Some(thread), Some(registers)) = (
            registered.ppe_thread(),
            registered.boundary_registers(self.time, self.time_base),
        ) else {
            return false;
        };
        let wake = DecrementerWake {
            unit,
            thread,
            pc: registers.pc,
            nothing_else_left,
        };
        let msrs = saved_msrs(&self.registry);
        let space = self.spaces.space_of(unit);
        let storage =
            crate::runtime::spaces::resolve_space_memory(&self.memory, &self.spaces, space);
        match self.hypervisor.wake_on_decrementer(&wake, storage, &msrs) {
            Ok(Some(resume)) => {
                self.resume_paused_thread(&resume);
                true
            }
            Ok(None) | Err(_) => false,
        }
    }

    /// Whether no unit runs and no event is pending, apart from the
    /// decrementer wakes and the display event.
    ///
    /// The display event does not count, because the display clock has no
    /// last event. A flip that can still complete counts, because its end can
    /// wake a thread; see [`Self::gpu_goes_on`].
    fn only_decrementers_left(&mut self) -> bool {
        // A transfer that lands at this tick can clear the reservation of a
        // unit that waits, so wake such units first.
        self.wake_reservation_lost_waiters();
        if self.registry.lowest_runnable_clock().is_some()
            || !self.timer_wakes.holds_only_decrementers()
            || self.gpu_goes_on()
        {
            return false;
        }
        // The read gives only the earliest event, so it runs without the
        // decrementer wakes, which can hide another event.
        let decrementers = std::mem::take(&mut self.timer_wakes);
        let other = self.next_unit_event_time();
        self.timer_wakes = decrementers;
        other.is_none()
    }
}

/// Whether `change` pauses a thread that its decrementer wakes.
fn pauses_with_decrementer_wake(change: &StateChange) -> bool {
    matches!(
        change,
        StateChange::Interrupt(change) if matches!(
            **change,
            InterruptChange::ThreadPaused(PausedThread {
                decrementer_wakes: true,
                ..
            })
        )
    )
}
