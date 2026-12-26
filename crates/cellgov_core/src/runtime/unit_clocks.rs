//! Fires each due event against the lowest runnable clock:
//! - DMA completions;
//! - timer wakes;
//! - the steps of a type 1 SPE's program segment request;
//! - display events and the ends of flip timers;
//! - the disk's completions.
//!
//! An event can fire only when no runnable step can start before its
//! tick [Fujimoto1990 p:33]. A scheduler that runs a unit ahead of the
//! lowest runnable clock can expose intervening events late to that unit.

use cellgov_dma::DmaCompletion;
use cellgov_time::GuestTicks;

use crate::timer_queue::TimerWake;

use super::Runtime;

/// The completions and deadlines one firing pass applied, for the trace.
pub(super) type FiredEvents = (Vec<(DmaCompletion, Option<Vec<u8>>)>, Vec<TimerWake>);

impl Runtime {
    /// The tick of the next event of [`Self::next_unit_event_time`] or the
    /// next display event, if any.
    pub(super) fn next_event_time(&self) -> Option<GuestTicks> {
        earlier(self.next_unit_event_time(), self.next_display_event())
    }

    /// The tick of the next event that a unit started, if any:
    /// - a DMA completion;
    /// - a step of an SPE's program segment request;
    /// - a timer deadline;
    /// - the end of a flip timer;
    /// - the completion of a disk request.
    ///
    /// A suspended queue never completes the transfers it holds, so they
    /// are not events.
    pub(super) fn next_unit_event_time(&self) -> Option<GuestTicks> {
        let dma = earlier(self.dma_queue.next_event_time(), self.next_segment_event());
        let wake = earlier(dma, self.timer_wakes.peek_deadline());
        let flip = earlier(wake, self.next_flip_timer());
        earlier(flip, self.next_storage_completion())
    }

    /// Fires events due by `cap` and the lowest runnable clock.
    ///
    /// A wake advances a unit's clock to at least the event tick. Each
    /// pass rechecks the lowest clock, which a wake can lower. With no
    /// runnable unit, only `cap` bounds firing. A run-stopping refusal
    /// prevents new passes. The pass that meets it also skips each
    /// remaining timer wake, segment request step, display event and disk
    /// completion.
    /// Restores the runtime's time on return.
    pub(super) fn fire_due_events(&mut self, cap: GuestTicks) -> FiredEvents {
        let now = self.time;
        let mut due = Vec::new();
        let mut timer_due = Vec::new();
        // The loop reads the next event first: most passes find none due,
        // and the lowest runnable clock costs more to read.
        while let Some(tick) = self.next_event_time().filter(|&tick| tick <= cap) {
            // A held transfer stays due, so the loop ends at the stop.
            if self.landed_refusal().is_some() {
                break;
            }
            let lowest = self.registry.lowest_runnable_clock();
            if lowest.is_some_and(|lowest| tick > lowest) {
                break;
            }
            self.time = tick;
            due.extend(self.fire_dma_completions());
            timer_due.extend(self.fire_timer_wakes());
            self.fire_segment_event();
            self.fire_display_event();
            // The disk's completions fire only here. No rule gives their
            // order against the other events of the same tick.
            self.fire_storage_completion();
            // A landing can clear the reservation of a unit that waits on
            // an event, and that unit also resumes at the landing's tick.
            self.wake_reservation_lost_waiters();
            self.registry.sync_clocks(tick);
        }
        self.time = now;
        (due, timer_due)
    }
}

/// The earlier of two ticks that can each be absent.
fn earlier(a: Option<GuestTicks>, b: Option<GuestTicks>) -> Option<GuestTicks> {
    a.into_iter().chain(b).min()
}
