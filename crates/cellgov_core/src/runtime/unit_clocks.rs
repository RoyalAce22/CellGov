//! Fires each due event against the lowest runnable clock.
//!
//! An event can fire only when no runnable step can start before its
//! tick [Fujimoto1990 p:33]. A scheduler that runs a unit ahead of the
//! lowest runnable clock can expose intervening events late to that unit.
//!
//! The actions that a device ends at a tick make a pass of their own, before
//! the other events of the tick. CellGov chose that place, and no source gives
//! it. See [`super::device_timer`].
//!
//! Events of one tick fire in this order:
//! 1. the SPU steps, the SPU interrupts and the device lines that waited for a
//!    runnable clock; see [`super::held_inputs`];
//! 2. the DMA completions;
//! 3. the step of a type 1 SPE's program segment request;
//! 4. the end of a flip timer, or the display event if no flip timer ends;
//! 5. the storage completion: of a disk request, or of a command of the
//!    Blu-ray drive if no disk request is due;
//! 6. the timer wakes;
//! 7. the hypercalls that waited for a runnable clock, each with the sample of
//!    the device lines that follows it.
//!
//! One pass fires one event for each of the items 3 to 5. If one of them
//! has a second event at the tick, a new pass fires it, and the timer wakes
//! wait for the last pass. A pass hands over at most one hypercall, and only
//! when no event of the items 1 to 6 is left at the tick.
//!
//! lv1 gives a part of this order. When a hardware thread enters lv1 for an
//! interrupt, lv1 drains the external interrupts, then tests the decrementer,
//! and then its own timer list. So the wake of a paused thread's decrementer
//! comes after each external interrupt. lv1 keeps a flip timer in that timer
//! list, and CellGov does not follow lv1 there: a flip timer ends before the
//! display event, the storage completion and the timer wakes of its tick.
//!
//! lv1 takes the external interrupts by the priority of the interrupt
//! controller. All SPE interrupts have priority 1.
//!
//! - [OFW-4.93 lv1 a:0x2C2E84-0x2C2F54] lv1 reads the pending port until no entry is valid.
//! - [CBEA p:257 s:21.3.1] A read of the port gives the pending interrupt of the highest priority.
//! - [OFW-4.93 lv1 a:0x3AF8C0-0x3AF8E0] lv1 routes each interrupt class of an SPU with priority 1.
//! - [CBE-Handbook p:283 s:9.8.2.3] The priority is the upper four bits of its byte in `INT_Route`.
//!
//! CellGov chose these parts, and no source gives them:
//! - The DMA completions come before the events of the devices, because a
//!   transfer is no interrupt.
//! - The external interrupts keep the order of the list among themselves. The
//!   priorities of the interrupts of the GPU and the south bridge are not
//!   known.
//! - A disk request completes before a drive command that is due at its tick.
//! - The order also holds for two events that two hardware threads take.
//! - The timer wakes of the other kinds fire with the decrementer wakes.
//!
//! The interrupts and the lines of item 1 are external interrupts, so they come
//! before the decrementer wakes, as lv1 orders them. The console has no order
//! for the other places of the items 1 and 7: such an input shares a tick with an event
//! only because of the costs that CellGov gives its steps. A hypercall comes
//! after each event of its tick, as in a commit that keeps nothing.
//!
//! Facts: `topic:lv1.dispatch.interrupt_order`.

use cellgov_dma::DmaCompletion;
use cellgov_mem::RegisterTick;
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
            ("a kept hypervisor input", self.held_inputs.next_tick()),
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

    /// The tick of the next event that is no kept input of the hypervisor, if
    /// any.
    pub(super) fn next_guest_event_time(&self) -> Option<GuestTicks> {
        earlier(self.next_started_event_time(), self.next_display_event())
    }

    /// The tick of the next event of [`Self::next_started_event_time`] or the
    /// next kept input of the hypervisor, if any.
    pub(super) fn next_unit_event_time(&self) -> Option<GuestTicks> {
        earlier(self.next_started_event_time(), self.held_inputs.next_tick())
    }

    /// The tick of the next event that a unit started, if any:
    /// - a DMA completion;
    /// - a step of an SPE's program segment request;
    /// - a timer deadline;
    /// - the end of a flip timer;
    /// - the end of a device's action, such as an audio transfer;
    /// - the completion of a disk request or of a drive command.
    ///
    /// A suspended queue never completes the transfers it holds, so they
    /// are not events.
    fn next_started_event_time(&self) -> Option<GuestTicks> {
        let dma = earlier(self.dma_queue.next_event_time(), self.next_segment_event());
        let wake = earlier(dma, self.timer_wakes.peek_deadline());
        let flip = earlier(wake, self.next_flip_timer());
        let storage = earlier(flip, self.next_storage_completion());
        earlier(storage, self.next_device_action())
    }

    /// Fires events due by `cap` and the lowest runnable clock.
    ///
    /// A wake advances a unit's clock to at least the event tick. Each
    /// pass rechecks the lowest clock, which a wake can lower. With no
    /// runnable unit, only `cap` bounds firing. A run-stopping refusal
    /// prevents new passes. The pass that meets it also skips each
    /// remaining DMA completion, segment request step, display event, storage
    /// completion, search for a segment command, timer wake and kept input of
    /// the hypervisor.
    /// Restores the runtime's time on return.
    ///
    /// Each event reads the masks of its own tick, and lv1's handler on a thread
    /// that the event interrupts reads the masks of that thread's clock. After
    /// the last event, the input of the commit itself reads the masks of the
    /// runtime's time.
    ///
    /// # Panics
    ///
    /// Panics in a debug build in these cases:
    /// - an event stays due through [`PASSES_AT_ONE_TICK`] passes;
    /// - an event changes a routed device line.
    pub(super) fn fire_due_events(&mut self, cap: GuestTicks) -> FiredEvents {
        let now = self.time;
        let mut due = Vec::new();
        let mut timer_due = Vec::new();
        let (mut last, mut passes) = (None, 0);
        let mut handed_over = false;
        // The loop reads the next event first: most passes find none due,
        // and the lowest runnable clock costs more to read.
        while let Some(tick) = self.next_event_time().filter(|&tick| tick <= cap) {
            // A held transfer stays due, so the loop ends at the stop.
            if self.landed_refusal().is_some() {
                break;
            }
            if self.end_device_actions(tick) {
                continue;
            }
            let lowest = self.registry.lowest_runnable_clock();
            if lowest.is_some_and(|lowest| tick > lowest) {
                break;
            }
            passes = if last == Some(tick) { passes + 1 } else { 1 };
            last = Some(tick);
            self.assert_passes_end(tick, passes);
            self.time = tick;
            self.reach_masks(tick);
            let lines = cfg!(debug_assertions).then(|| self.device_lines_now());
            self.hand_over_held_interrupts();
            // No transfer lands after a refusal of a kept input.
            if self.landed_refusal().is_none() {
                due.extend(self.fire_dma_completions());
            }
            self.fire_segment_event();
            self.fire_display_event();
            self.fire_storage_completion();
            // A transfer or a sector can queue the block that an SPE waits
            // for. The timer wakes read whether the SPE still waits.
            self.find_segment_commands();
            handed_over |= self.fire_wakes_then_held_call(tick, &mut timer_due);
            // A landing can clear the reservation of a unit that waits on
            // an event, and that unit also resumes at the landing's tick.
            self.wake_reservation_lost_waiters();
            self.registry.sync_clocks(tick);
            debug_assert!(
                lines.is_none_or(|lines| lines == self.device_lines_now()),
                "an event of tick {} changed a device line, but a commit keeps only the lines \
                 that its own batch changed",
                tick.raw()
            );
        }
        self.time = now;
        if handed_over {
            self.memory.set_register_tick(RegisterTick(now.raw()));
        }
        self.reach_masks_of_commit();
        (due, timer_due)
    }

    /// Fires the timer wakes of `tick`, the runtime's time, into `timer_due`,
    /// and then hands over at most one kept hypercall. Does neither while an
    /// event of the items 3 to 5 of the module's list is due. Returns whether it
    /// handed one over.
    fn fire_wakes_then_held_call(
        &mut self,
        tick: GuestTicks,
        timer_due: &mut Vec<TimerWake>,
    ) -> bool {
        // The segment, display and storage calls fire one event each. The
        // wakes wait for the pass that leaves none of them due.
        if self.event_before_the_wakes_is_due() {
            // `fire_timer_wakes` traces the invariant breaks of its pass.
            // A refusal can make this pass the last one.
            self.drain_invariant_breaks_to_trace();
            return false;
        }
        timer_due.extend(self.fire_timer_wakes());
        let call_is_next = self.held_call_is_next(tick);
        if call_is_next {
            self.hand_over_held_call();
        }
        call_is_next
    }

    /// Whether a kept hypercall is due at `tick`, the runtime's time, and no
    /// other event is.
    fn held_call_is_next(&self, tick: GuestTicks) -> bool {
        self.held_inputs.call_is_due(tick)
            && self.landed_refusal().is_none()
            && (self.next_guest_event_time()).is_none_or(|event| event > tick)
    }

    /// Whether an event of the items 3 to 5 of the module's list is due at the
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
