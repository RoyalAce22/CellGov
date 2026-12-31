//! Fires each due event against the lowest runnable clock.
//!
//! An event can fire only when no runnable step can start before its
//! tick [Fujimoto1990 p:33]. A scheduler that runs a unit ahead of the
//! lowest runnable clock can expose intervening events late to that unit.
//!
//! Events of one tick fire in this order:
//! 1. the DMA completions;
//! 2. the step of a type 1 SPE's program segment request;
//! 3. the end of a flip timer, or the display event if no flip timer ends;
//! 4. the storage completion: of a disk request, or of a command of the
//!    Blu-ray drive if no disk request is due;
//! 5. the timer wakes.
//!
//! One pass fires one event for each of the items 2 to 4. If one of them
//! has a second event at the tick, a new pass fires it, and the timer wakes
//! wait for the last pass.
//!
//! lv1 gives a part of this order. When a hardware thread enters lv1 for an
//! interrupt, lv1 drains the external interrupts, then tests the decrementer,
//! and then its own timer list. So the wake of a paused thread's decrementer
//! comes after each external interrupt. lv1 keeps a flip timer in that timer
//! list, and CellGov does not follow lv1 there: a flip timer ends before the
//! display event, the storage completion and the timer wakes of its tick.
//!
//! CellGov chose these parts, and no source gives them:
//! - The DMA completions come first, because a transfer is no interrupt.
//! - The external interrupts keep the order of the list among themselves.
//! - A disk request completes before a drive command that is due at its tick.
//! - The order also holds for two events that two hardware threads take.
//! - The timer wakes of the other kinds fire with the decrementer wakes.
//!
//! Facts: `topic:lv1.dispatch.interrupt_order`.

use cellgov_dma::DmaCompletion;
use cellgov_time::GuestTicks;

use crate::timer_queue::TimerWake;

use super::Runtime;

/// The completions and deadlines one firing pass applied, for the trace.
pub(super) type FiredEvents = (Vec<(DmaCompletion, Option<Vec<u8>>)>, Vec<TimerWake>);

/// The most firing passes that one call makes at one tick. Each pass fires an
/// event, and no run holds this many events at one tick.
pub(super) const PASSES_AT_ONE_TICK: u32 = 1 << 16;

impl Runtime {
    /// Checks in a debug build that the firing passes at `tick` still end.
    ///
    /// # Panics
    ///
    /// Panics in a debug build when `passes` is past [`PASSES_AT_ONE_TICK`].
    /// The message names each kind of event that stays due.
    pub(super) fn assert_passes_end(&self, tick: GuestTicks, passes: u32) {
        debug_assert!(
            passes <= PASSES_AT_ONE_TICK,
            "{PASSES_AT_ONE_TICK} firing passes at tick {} left these events due: {}",
            tick.raw(),
            self.events_due_by(tick).join(", ")
        );
    }

    /// The name of each kind of event that is due by `tick`.
    fn events_due_by(&self, tick: GuestTicks) -> Vec<&'static str> {
        [
            ("a DMA completion", self.dma_queue.next_event_time()),
            ("an SPE segment step", self.next_segment_event()),
            ("a timer wake", self.timer_wakes.peek_deadline()),
            ("the end of a flip timer", self.next_flip_timer()),
            ("a storage completion", self.next_storage_completion()),
            ("a display event", self.next_display_event()),
        ]
        .into_iter()
        .filter(|(_, at)| at.is_some_and(|at| at <= tick))
        .map(|(name, _)| name)
        .collect()
    }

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
    /// - the completion of a disk request or of a drive command.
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
    /// remaining segment request step, display event, storage completion,
    /// search for a segment command and timer wake.
    /// Restores the runtime's time on return.
    ///
    /// # Panics
    ///
    /// Panics in a debug build when an event stays due through
    /// [`PASSES_AT_ONE_TICK`] passes.
    pub(super) fn fire_due_events(&mut self, cap: GuestTicks) -> FiredEvents {
        let now = self.time;
        let mut due = Vec::new();
        let mut timer_due = Vec::new();
        let (mut last, mut passes) = (None, 0);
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
            passes = if last == Some(tick) { passes + 1 } else { 1 };
            last = Some(tick);
            self.assert_passes_end(tick, passes);
            self.time = tick;
            due.extend(self.fire_dma_completions());
            self.fire_segment_event();
            self.fire_display_event();
            self.fire_storage_completion();
            // A transfer or a sector can queue the block that an SPE waits
            // for. The timer wakes read whether the SPE still waits.
            self.find_segment_commands();
            // The segment, display and storage calls fire one event each. The
            // wakes wait for the pass that leaves none of them due.
            if self.event_before_the_wakes_is_due() {
                // `fire_timer_wakes` traces the invariant breaks of its pass.
                // A refusal can make this pass the last one.
                self.drain_invariant_breaks_to_trace();
            } else {
                timer_due.extend(self.fire_timer_wakes());
            }
            // A landing can clear the reservation of a unit that waits on
            // an event, and that unit also resumes at the landing's tick.
            self.wake_reservation_lost_waiters();
            self.registry.sync_clocks(tick);
        }
        self.time = now;
        (due, timer_due)
    }

    /// Whether an event of the items 2 to 4 of the module's list is due at the
    /// runtime's time. The timer wakes of a tick wait for these events.
    fn event_before_the_wakes_is_due(&self) -> bool {
        self.segment_event_is_due()
            || self.display_event_is_due()
            || self.storage_completion_is_due()
    }
}

/// The earlier of two ticks that can each be absent.
fn earlier(a: Option<GuestTicks>, b: Option<GuestTicks>) -> Option<GuestTicks> {
    a.into_iter().chain(b).min()
}
