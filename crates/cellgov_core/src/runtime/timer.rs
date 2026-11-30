//! Timer-wake firing. [`Runtime::fire_timer_wakes`] runs per commit, at
//! step entry before the scheduler selects a unit, and in the
//! all-blocked time warp. It resumes units whose deadline arrived.

use cellgov_time::GuestTicks;

use crate::timer_queue::{TimerWake, TimerWakeKind};

use super::Runtime;

impl Runtime {
    /// Pop and resolve timer wakes whose deadline has arrived; returns
    /// the fired list for trace recording. A due entry whose unit is
    /// already `Finished` does not fire and stays out of the list, so
    /// no `UnitWoken` record names the unit.
    ///
    /// A wake runs only while the runtime holds no run-stopping refusal.
    /// When a refusal latches, the wakes that did not run go back to the
    /// queue under their own keys.
    pub(super) fn fire_timer_wakes(&mut self) -> Vec<TimerWake> {
        if self.timer_wakes.is_empty() {
            // Breaks buffered by earlier work in this commit still
            // trace at this boundary even with nothing to fire.
            self.drain_invariant_breaks_to_trace();
            return Vec::new();
        }
        let mut due = self.timer_wakes.pop_due_keyed(self.time).into_iter();
        let mut fired = Vec::with_capacity(due.len());
        while let Some(popped) = due.next() {
            if self.landed_refusal().is_some() {
                self.timer_wakes
                    .restore(std::iter::once(popped).chain(due.by_ref()));
                break;
            }
            let wake = popped.wake;
            // The exit sweep cancels the deadline of each unit it
            // finishes (see the `runtime` module docs). This skip is the
            // backstop for an entry that outlives the sweep.
            if self.registry.effective_status(wake.unit) == Some(cellgov_exec::UnitStatus::Finished)
            {
                continue;
            }
            match wake.kind {
                TimerWakeKind::Sleep => {
                    self.resolve_sync_wakes(&[wake.unit]);
                }
                TimerWakeKind::UnitEvent => {
                    // Another waker can have ended the stall first; the
                    // unit then needs nothing from this deadline.
                    if !self.stall_ends(wake.unit, cellgov_exec::StallWake::Event, false) {
                        continue;
                    }
                    self.registry
                        .set_status_override(wake.unit, cellgov_exec::UnitStatus::Runnable);
                }
                TimerWakeKind::Decrementer => {
                    if !self.wake_on_decrementer(wake.unit) {
                        continue;
                    }
                }
                TimerWakeKind::SyncWait(reason) => {
                    let expired = self.lv2_host.expire_wait(reason, wake.unit, self.time);
                    // Expiry effects repair structs the expiring
                    // waiter's syscall named, so they land in its space.
                    let waiter_space = self.spaces.space_of(wake.unit);
                    self.apply_lv2_effects(&expired.effects, waiter_space);
                    if cfg!(debug_assertions) {
                        crate::runtime::lv2_dispatch::check_response_updates(
                            "fire_timer_wakes",
                            &self.syscall_responses,
                            &expired.woken_unit_ids,
                            &expired.response_updates,
                        );
                    }
                    for (waiter, response) in expired.response_updates {
                        // The expiring unit's own entry is already
                        // popped; this covers hypothetical peers.
                        self.timer_wakes.cancel(waiter);
                        let _ = self.syscall_responses.try_take(waiter);
                        let _ = self.syscall_responses.insert(waiter, response);
                    }
                    self.resolve_sync_wakes(&expired.woken_unit_ids);
                }
            }
            fired.push(wake);
        }
        // Breaks logged by expire_wait (or the sync-wake resolver)
        // during this firing pass trace at this boundary, not at the
        // next syscall dispatch.
        self.drain_invariant_breaks_to_trace();
        fired
    }

    /// Register a wake-at-deadline for a parked timed wait. Timeout 0
    /// is wait-forever per the PS3 ABI; `None` is a non-wait request.
    pub(super) fn register_wait_deadline(
        &mut self,
        source: cellgov_event::UnitId,
        reason: cellgov_lv2::Lv2BlockReason,
        timeout_usec: Option<u64>,
    ) {
        let Some(usec) = timeout_usec else { return };
        if usec == 0 {
            return;
        }
        let deadline = self.deadline_after_usec(usec);
        let displaced = self
            .timer_wakes
            .insert(deadline, source, TimerWakeKind::SyncWait(reason));
        if let Some(prior) = displaced {
            self.lv2_host.log_invariant_break(
                "runtime.register_wait_deadline_timer_wake_displaced",
                format_args!(
                    "{source:?} parked with {prior:?} still live, so the wake path that \
                     resolved its previous wait failed to cancel the deadline"
                ),
            );
        }
    }

    /// Absolute wake deadline for a wait of `usec` microseconds from
    /// the current guest time, saturating at the tick ceiling.
    pub(super) fn deadline_after_usec(&self, usec: u64) -> GuestTicks {
        let delta_ticks = cellgov_time::usec_to_ticks(usec);
        GuestTicks::new(self.time.raw().saturating_add(delta_ticks))
    }
}

#[cfg(test)]
#[path = "tests/timer_wake_refusal_tests.rs"]
mod refusal_tests;

#[cfg(test)]
#[path = "tests/timer_wake_mid_pass_refusal_tests.rs"]
mod mid_pass_refusal_tests;
