//! Pending-response parks, timer-wake arms and response restages.
//!
//! A unit holds at most one pending response and at most one live timer
//! deadline. A park or an arm that displaces an earlier entry logs a
//! named invariant break; the site strings feed the bench witness.

use cellgov_event::UnitId;
use cellgov_exec::UnitStatus;
use cellgov_lv2::PendingResponse;
use cellgov_time::GuestTicks;

use crate::timer_queue::TimerWakeKind;

use super::Runtime;

impl Runtime {
    /// Store `pending` for `source` and block it.
    ///
    /// `blocked` is the verb phrase of the displacement break, such as
    /// `"blocked again"`. `caller` names the site in the debug assertion.
    #[inline]
    pub(super) fn park_pending(
        &mut self,
        source: UnitId,
        pending: PendingResponse,
        site: &'static str,
        blocked: &str,
        caller: &str,
    ) {
        let displaced = self.syscall_responses.insert(source, pending);
        if let Some(prev) = &displaced {
            self.lv2_host.log_invariant_break(
                site,
                format_args!(
                    "{source:?} {blocked} with {prev:?} still pending, so the earlier \
                     response is overwritten and its wake never reaches the guest"
                ),
            );
        }
        debug_assert!(
            displaced.is_none(),
            "{caller}: source {source:?} already had a pending response: {displaced:?}"
        );
        self.registry
            .set_status_override(source, UnitStatus::Blocked);
    }

    /// Queue a wake of `kind` for `source` at `deadline`.
    ///
    /// `parked` is the verb phrase of the displacement break, such as
    /// `"parked on a timer sleep"`.
    #[inline]
    pub(super) fn arm_timer_wake(
        &mut self,
        deadline: GuestTicks,
        source: UnitId,
        kind: TimerWakeKind,
        site: &'static str,
        parked: &str,
    ) {
        if let Some(prior) = self.timer_wakes.insert(deadline, source, kind) {
            self.lv2_host.log_invariant_break(
                site,
                format_args!(
                    "{source:?} {parked} with {prior:?} still live, so the wake path that \
                     resolved its previous wait failed to cancel the deadline"
                ),
            );
        }
    }

    /// Replace the pending response of `waiter` with `response`.
    ///
    /// The restage drains the old entry before the insert, so the insert
    /// contract holds. The restage also cancels any timer deadline of the
    /// original wait: the cond two-hop converts a timed cond wait into an
    /// untimed mutex wait.
    #[inline]
    pub(super) fn restage_response(&mut self, waiter: UnitId, response: PendingResponse) {
        self.timer_wakes.cancel(waiter);
        let _ = self.syscall_responses.try_take(waiter);
        let _ = self.syscall_responses.insert(waiter, response);
    }

    /// Apply [`Self::restage_response`] to each update, in order.
    #[inline]
    pub(super) fn restage_responses(&mut self, updates: Vec<(UnitId, PendingResponse)>) {
        for (waiter, response) in updates {
            self.restage_response(waiter, response);
        }
    }
}
