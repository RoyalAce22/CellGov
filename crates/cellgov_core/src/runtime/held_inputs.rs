//! Keeps an input of the hypervisor until no runnable clock is before its tick.
//!
//! The scheduler lets a step end after the clock of another runnable unit. That
//! unit can still act before the end of the step, and an event can be due
//! there. The hypervisor cannot undo an answer, so it must see its inputs in
//! the order of guest time [Fujimoto1990 p:41]. The runtime therefore keeps
//! such an input as an event of its tick, and [`Runtime::fire_due_events`]
//! hands it over.
//!
//! An input whose tick no runnable clock is before reaches the hypervisor in
//! its own commit. A run with one runnable unit keeps no input.
//!
//! A scheduler other than [`crate::LowestClockScheduler`] can choose a unit
//! with a kept hypercall. [`Runtime::hand_over_ahead`] then hands the call over
//! early.
//!
//! Two kept inputs of one tick go in this order: an input with no hypercall
//! before one with a hypercall, and then the lower unit id first. The console
//! has no such order to follow: two inputs share a tick only because of the
//! costs that CellGov gives its steps.

use std::collections::BTreeMap;

use cellgov_event::UnitId;
use cellgov_exec::ExecutionStepResult;
use cellgov_mem::lanes::{self, source, LaneValue, ObjectLanes};
use cellgov_mem::{ByteRange, GuestAddr, Line, RegisterTick};
use cellgov_ps3_abi::hw::spu::{SPU_IN_MBOX_DEPTH, SPU_MBOX_STAT_OFFSET};
use cellgov_ps3_abi::lv1::spe::LOGICAL_SPE_PROBLEM_OFFSET;
use cellgov_sync::MailboxId;
use cellgov_time::GuestTicks;

use super::spu_area::word_of;
use super::spu_channels::OutboundMailbox;
use super::unit_clocks::FiredEvents;
use super::Runtime;

/// The parts of a hypercall that the caller's step gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Call {
    /// The hypercall number, r11.
    pub(super) number: u64,
    /// r3 to r10.
    pub(super) inputs: [u64; 8],
    /// The address of the `sc`.
    pub(super) pc: u64,
    /// The link register at the `sc`.
    pub(super) lr: u64,
    /// The count of steps up to the end of the caller's step. Only the record
    /// of the call reads it, so it has no lane.
    pub(super) step: u64,
}

impl Call {
    /// The hypercall that the step `step` yielded in `result`, if any.
    pub(super) fn of(result: &ExecutionStepResult, step: usize) -> Option<Self> {
        let [number, inputs @ ..] = result.syscall_args?;
        // Only `LocalDiagnostics::with_pc_lr_syscall_lev` sets a LEV, and it sets the pc and lr too.
        debug_assert!(
            result.local_diagnostics.pc.is_some(),
            "hypercall yield without a pc"
        );
        Some(Self {
            number,
            inputs,
            pc: result.local_diagnostics.pc.unwrap_or_default(),
            lr: result.local_diagnostics.lr.unwrap_or_default(),
            step: step as u64,
        })
    }
}

/// What a kept step of an SPU changed that its area hides until the end of the
/// step.
///
/// The unit and its mailboxes already hold the change. The area shows other
/// effects of the step at once when a store of another unit rewrites its
/// registers: a wait in `SPU_Status`, the free entries of the inbound mailbox,
/// the counts and the data of `SPU_ChnlCnt` and `SPU_ChnlData`, and a queued
/// command in `MFC_CNTL`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct KeptSpuStep {
    /// The status word of the stop, if the SPU stopped. A run request after the
    /// end of the step can take the stop from the unit before the area shows it.
    pub(super) stop: Option<u32>,
    /// The SPU wrote `SPU_Out_Mbox`.
    message: bool,
    /// The SPU wrote `SPU_Out_Intr_Mbox`.
    interrupt_message: bool,
    /// The SPU read the last message of its inbound mailbox. A store after the
    /// end of the step can put another one in before the area shows it.
    pub(super) emptied: bool,
}

/// A device line that a step made high or unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RisenLine {
    /// The device interrupt of the line.
    interrupt: u64,
    /// The line from the end of the step on.
    line: Line,
    /// The line that a reader at an earlier tick finds. `None` after a commit
    /// at an earlier tick changed the line: the reader then finds the line of
    /// the register file.
    earlier: Option<Line>,
}

/// The input that the commit of one step gives the hypervisor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Input {
    call: Option<Call>,
    /// The step of an SPU behind an area. The area shows the step at this tick,
    /// and the SPU then sends its interrupts. Both come before the lines.
    spu_step: Option<KeptSpuStep>,
    /// The device lines that the step made high or unknown, in the order of
    /// [`cellgov_lv1::DeviceLines::sample`]. With a hypercall, they come after
    /// it.
    lines: Vec<RisenLine>,
    /// The physical SPU and the class of each SPU interrupt that the step made
    /// due. They come before the lines.
    spu_interrupts: Vec<(u64, usize)>,
}

/// An input with its place in the order.
struct Placed<'a> {
    tick: GuestTicks,
    unit: UnitId,
    input: &'a Input,
}

/// Lane fields of one kept input:
///
/// 1. the tick
/// 2. the unit
/// 3. a hypercall: its number plus one, r3 to r10, the pc and the LR
/// 4. each line: its device interrupt, then its level, plus 4 times one more
///    than the level that a reader at an earlier tick finds, if the input gives
///    that level. A level is 0 for low, 1 for high and 2 for unknown
/// 5. each SPU interrupt: its physical SPU, then its class plus one
/// 6. the step of an SPU: 1, then each flag of [`KeptSpuStep`], then the status
///    word of the stop
impl LaneValue for Placed<'_> {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.tick.raw());
        lanes.lane(2, 0, self.unit.raw());
        if let Some(call) = self.input.call {
            lanes.lane(3, 0, call.number.wrapping_add(1));
            for (slot, value) in (1..).zip(call.inputs.into_iter().chain([call.pc, call.lr])) {
                lanes.lane(3, slot, value);
            }
        }
        let level = |line| match line {
            Line::Low => 0,
            Line::High => 1,
            Line::Unknown => 2,
        };
        for (slot, risen) in (0..).zip(&self.input.lines) {
            let earlier = risen.earlier.map_or(0, |line| level(line) + 1);
            lanes.lane(4, 2 * slot, risen.interrupt);
            lanes.lane(4, 2 * slot + 1, level(risen.line) + 4 * earlier);
        }
        for (slot, &(spu, class)) in (0..).zip(&self.input.spu_interrupts) {
            lanes.lane(5, 2 * slot, spu);
            lanes.lane(5, 2 * slot + 1, class as u64 + 1);
        }
        if let Some(step) = self.input.spu_step {
            let KeptSpuStep {
                stop,
                message,
                interrupt_message,
                emptied,
            } = step;
            let flags = [true, stop.is_some(), message, interrupt_message, emptied];
            for (slot, flag) in (0..).zip(flags) {
                lanes.lane(6, slot, u64::from(flag));
            }
            lanes.lane(6, 5, u64::from(stop.unwrap_or_default()));
        }
    }
}

/// The inputs that wait.
#[derive(Debug, Clone, Default)]
pub(super) struct HeldInputs {
    /// By tick and then by unit.
    inputs: BTreeMap<(GuestTicks, UnitId), Input>,
    /// The tick of the commit that runs, and the lines that its step made high
    /// or unknown. Empty between two commits, so no hash covers it.
    risen: (GuestTicks, Vec<RisenLine>),
    /// The SPU interrupts of the commit that runs, while it fires the events
    /// before them. Empty between two commits.
    sending: Vec<(u64, usize)>,
}

impl HeldInputs {
    pub(super) fn is_empty(&self) -> bool {
        self.inputs.is_empty()
    }

    /// The tick of the first input, if any.
    pub(super) fn next_tick(&self) -> Option<GuestTicks> {
        self.inputs.first_key_value().map(|(&(tick, _), _)| tick)
    }

    /// The level at `tick` of each device interrupt whose line a later step made
    /// high or unknown. The first such step gives the level.
    fn levels_before_rises(&self, tick: GuestTicks) -> Vec<(u64, Line)> {
        let kept = self
            .inputs
            .iter()
            .map(|(&(at, _), input)| (at, &input.lines));
        // The running commit took the level from each kept rise after it, so its
        // own rises can come last.
        let risen = kept.chain([(self.risen.0, &self.risen.1)]);
        let later = risen.filter(|&(at, _)| at > tick);
        let mut levels: Vec<(u64, Line)> = Vec::new();
        for risen in later.flat_map(|(_, lines)| lines) {
            let first = levels.iter().all(|&(id, _)| id != risen.interrupt);
            if let Some(level) = risen.earlier.filter(|_| first) {
                levels.push((risen.interrupt, level));
            }
        }
        levels
    }

    /// Notes that a commit at `tick` changed the line of `interrupt`. A reader
    /// from that tick on finds the line of the register file.
    fn note_changed_line(&mut self, tick: GuestTicks, interrupt: u64) {
        let later = self.inputs.iter_mut().filter(|((at, _), _)| *at > tick);
        for risen in later.flat_map(|(_, input)| &mut input.lines) {
            if risen.interrupt == interrupt {
                risen.earlier = None;
            }
        }
    }

    /// Whether the interrupt of `class` of the physical SPU `spu` waits.
    pub(super) fn holds_spu_interrupt(&self, spu: u64, class: usize) -> bool {
        let kept = self.inputs.values().map(|input| &input.spu_interrupts);
        kept.chain([&self.sending])
            .any(|interrupts| interrupts.contains(&(spu, class)))
    }

    /// Whether a kept step of the SPU `unit` has the change that `hides` reads.
    fn hides(&self, unit: UnitId, hides: impl Fn(&KeptSpuStep) -> bool) -> bool {
        let mut inputs = self.inputs.iter();
        inputs
            .any(|(&(_, by), input)| by == unit && input.spu_step.is_some_and(|step| hides(&step)))
    }

    /// Whether a kept step stopped the SPU `unit`. The SPU still runs for the
    /// units that are behind.
    pub(super) fn hides_spu_stop(&self, unit: UnitId) -> bool {
        self.hides(unit, |step| step.stop.is_some())
    }

    /// Whether a kept step that ended after `tick` stopped the SPU `unit`. A
    /// store at `tick` then finds a running SPU. A store at or after the end of
    /// the step finds a stopped one.
    pub(super) fn spu_stops_after(&self, unit: UnitId, tick: GuestTicks) -> bool {
        self.inputs.iter().any(|(&(at, by), input)| {
            let stops = input.spu_step.is_some_and(|step| step.stop.is_some());
            at > tick && by == unit && stops
        })
    }

    /// Takes the kept step of the SPU `unit`, if any, with the tick at which it
    /// ends. The other inputs of that tick stay.
    pub(super) fn take_spu_step(&mut self, unit: UnitId) -> Option<(GuestTicks, KeptSpuStep)> {
        let mut inputs = self.inputs.iter_mut();
        let step = inputs.find_map(|(&(end, by), input)| {
            let step = input.spu_step.take_if(|_| by == unit)?;
            Some((end, step))
        });
        self.inputs.retain(|_, input| *input != Input::default());
        step
    }

    /// Keeps the SPU interrupts `due` of a step that `unit` ended at `tick`.
    pub(super) fn keep_spu_interrupts(
        &mut self,
        unit: UnitId,
        tick: GuestTicks,
        due: Vec<(u64, usize)>,
    ) {
        if !due.is_empty() {
            self.inputs.entry((tick, unit)).or_default().spu_interrupts = due;
        }
    }

    /// Notes a store of a message to the inbound mailbox of the SPU `unit` at
    /// `tick`. A kept step that ended after it read an earlier message, so it
    /// did not empty the mailbox.
    pub(super) fn note_inbound_message(&mut self, unit: UnitId, tick: GuestTicks) {
        for (&(at, by), input) in &mut self.inputs {
            if let Some(step) = input.spu_step.as_mut().filter(|_| at > tick && by == unit) {
                step.emptied = false;
            }
        }
    }

    /// Whether a kept step of the SPU `unit` wrote the message in `mailbox`.
    pub(super) fn hides_message_of(&self, unit: UnitId, mailbox: OutboundMailbox) -> bool {
        self.hides(unit, |step| match mailbox {
            OutboundMailbox::Message => step.message,
            OutboundMailbox::Interrupt => step.interrupt_message,
        })
    }

    /// Whether a kept step of the SPU `unit` emptied its inbound mailbox.
    pub(super) fn hides_empty_mailbox(&self, unit: UnitId) -> bool {
        self.hides(unit, |step| step.emptied)
    }

    /// Whether a hypercall is due by `tick`.
    pub(super) fn call_is_due(&self, tick: GuestTicks) -> bool {
        self.first_call(tick).is_some()
    }

    fn first_call(&self, tick: GuestTicks) -> Option<(GuestTicks, UnitId)> {
        let mut due = self.inputs.iter().take_while(|((at, _), _)| *at <= tick);
        due.find_map(|(&key, input)| input.call.map(|_| key))
    }

    /// Takes the first input with no hypercall that is due by `tick`, with its
    /// unit.
    fn take_without_call(&mut self, tick: GuestTicks) -> Option<(UnitId, Input)> {
        let mut due = self.inputs.iter().take_while(|((at, _), _)| *at <= tick);
        let key = due.find_map(|(&key, input)| input.call.is_none().then_some(key))?;
        self.inputs.remove(&key).map(|input| (key.1, input))
    }

    /// Drops the kept step of `unit`, which runs behind the area of `spu`, and
    /// the interrupts of `spu`. Returns whether it dropped a step.
    fn drop_spu(&mut self, spu: u64, unit: UnitId) -> bool {
        let mut stepped = false;
        for (&(_, by), input) in &mut self.inputs {
            input.spu_interrupts.retain(|&(of, _)| of != spu);
            stepped |= by == unit && input.spu_step.take().is_some();
        }
        self.inputs.retain(|_, input| *input != Input::default());
        self.sending.retain(|&(of, _)| of != spu);
        stepped
    }

    /// The sync-state terms. No kept input gives no term.
    pub(super) fn sync_term(&self) -> u128 {
        let placed = self
            .inputs
            .iter()
            .map(|(&(tick, unit), input)| Placed { tick, unit, input });
        (0..).zip(placed).fold(0u128, |sum, (index, input)| {
            sum.wrapping_add(lanes::value_term(source::HELD_INPUT, index, &input))
        })
    }
}

impl Runtime {
    /// Whether the clock of a runnable unit is before the runtime's time.
    ///
    /// The caller syncs the unit clocks first.
    pub(super) fn a_clock_is_behind(&self) -> bool {
        let lowest = self.registry.lowest_runnable_clock();
        lowest.is_some_and(|lowest| lowest < self.time)
    }

    /// Checks in a debug build that the hypervisor gets the input of the
    /// runtime's time in order.
    ///
    /// # Panics
    ///
    /// Panics in a debug build when a runnable clock is before the runtime's
    /// time, unless [`Self::hand_over_ahead`] runs.
    pub(super) fn assert_input_in_order(&self) {
        debug_assert!(
            self.input_ahead || !self.a_clock_is_behind(),
            "the hypervisor gets an input of tick {} while a runnable clock is at {:?}",
            self.time.raw(),
            self.registry.lowest_runnable_clock()
        );
    }

    /// Hands the hypercall that `source` yielded in `result` to the
    /// hypervisor, or keeps it while a runnable clock is before the runtime's
    /// time. Returns whether the runtime kept it.
    pub(super) fn hand_over_or_keep_call(
        &mut self,
        result: &ExecutionStepResult,
        source: UnitId,
    ) -> bool {
        if !self.a_clock_is_behind() {
            self.assert_no_event_before_call();
            self.dispatch_hypercall(result, source);
            return false;
        }
        let Some(call) = Call::of(result, self.steps_taken) else {
            return false;
        };
        let input = Input {
            call: Some(call),
            lines: self.held_inputs.risen.1.clone(),
            ..Input::default()
        };
        self.held_inputs.inputs.insert((self.time, source), input);
        true
    }

    /// Keeps the device lines that the step of `source` made high or unknown.
    ///
    /// A line that was high before the step already gave its event.
    pub(super) fn keep_risen_lines(&mut self, source: UnitId) {
        let lines = self.held_inputs.risen.1.clone();
        if !lines.is_empty() {
            self.input_of(source).lines = lines;
        }
    }

    /// The input of the commit of `source` at the runtime's time.
    fn input_of(&mut self, source: UnitId) -> &mut Input {
        let key = (self.time, source);
        self.held_inputs.inputs.entry(key).or_default()
    }

    /// Keeps the step that the SPU `source` took behind an area, while a
    /// runnable clock is before the runtime's time. Returns whether the runtime
    /// kept it.
    ///
    /// A thread that sees the mailbox or the status of the SPU then sees it no
    /// earlier than lv1 gets the interrupt.
    pub(super) fn keep_spu_step(&mut self, source: UnitId) -> bool {
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(self.time);
        let behind = self.a_clock_is_behind();
        if behind {
            self.input_of(source).spu_step = Some(self.unshown_spu_step(source));
        }
        behind
    }

    /// What the last step of the SPU `unit` changed. The window of
    /// `SPU_Mbox_Stat` still has the counts from before the step.
    fn unshown_spu_step(&self, unit: UnitId) -> KeptSpuStep {
        let mut areas = self.spu_areas.0.values();
        let area = areas.find(|area| area.unit == unit);
        let at = area.map(|area| {
            area.at.area + LOGICAL_SPE_PROBLEM_OFFSET + u64::from(SPU_MBOX_STAT_OFFSET)
        });
        let window = at.and_then(|at| ByteRange::new(GuestAddr::new(at), 4));
        let shown = window.and_then(|window| self.memory.read(window));
        debug_assert!(shown.is_some(), "the area of {unit:?} has no SPU_Mbox_Stat");
        let shown = shown.map_or(0, |bytes| word_of(&bytes));
        let wrote =
            |mailbox, count: u64| count == 0 && self.spu_outbound_message(unit, mailbox).is_some();
        let inbound = self.mailbox_registry.get(MailboxId::new(unit.raw()));
        KeptSpuStep {
            // A stopped SPU takes no step, so this step made the stop.
            stop: self.unit_stop_registers(unit).map(|stop| stop.status),
            message: wrote(OutboundMailbox::Message, shown & 0xFF),
            interrupt_message: wrote(OutboundMailbox::Interrupt, shown >> 16 & 0xFF),
            emptied: shown >> 8 & 0xFF < u64::from(SPU_IN_MBOX_DEPTH)
                && inbound.is_some_and(|mailbox| mailbox.is_empty()),
        }
    }

    /// Whether a kept step of `spu` wrote the message in `mailbox`.
    pub(super) fn hides_spu_message(&self, spu: u64, mailbox: OutboundMailbox) -> bool {
        let area = self.spu_areas.0.get(&spu);
        area.is_some_and(|area| self.held_inputs.hides_message_of(area.unit, mailbox))
    }

    /// Fires each event before the runtime's time, ahead of the SPU interrupts
    /// `due` of the commit of `source`, and adds those events to `fired`.
    ///
    /// Then it keeps the interrupts while a runnable clock is before the
    /// runtime's time. If none is, the kept interrupts and lines of this tick go
    /// to the hypervisor ahead of `due`. Returns whether the commit sends none:
    /// the runtime keeps them, or an event or a kept input latched a
    /// run-stopping refusal.
    pub(super) fn keep_spu_interrupts_behind_earlier_events(
        &mut self,
        source: UnitId,
        due: Vec<(u64, usize)>,
        fired: &mut FiredEvents,
    ) -> bool {
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(self.time);
        self.held_inputs.sending = due;
        if let Some(before) = self.time.raw().checked_sub(1) {
            let (transfers, wakes) = self.fire_due_events(GuestTicks::new(before));
            fired.0.extend(transfers);
            fired.1.extend(wakes);
        }
        let behind = self.a_clock_is_behind();
        if !behind && self.landed_refusal().is_none() {
            self.hand_over_held_interrupts();
        }
        let due = std::mem::take(&mut self.held_inputs.sending);
        if self.landed_refusal().is_some() {
            return true;
        }
        if behind && !due.is_empty() {
            self.input_of(source).spu_interrupts = due;
        }
        behind
    }

    /// Drops the kept step and the kept interrupts of each SPU that lv1 took
    /// back. The take-back is at an earlier tick, so no thread sees the step
    /// and lv1 gets no interrupt of it.
    ///
    /// The kept lines stay, because a line belongs to a device and not to the
    /// SPU. An SPU that no logical SPE held yet keeps its inputs.
    ///
    /// Facts: `hw.spu.area_reset.take_back`,
    /// `hw.spu.area_reset.interrupt_masks`,
    /// `hw.spu.area_reset.interrupt_status`,
    /// `lv1.spe.type_0_teardown.2`, `lv1.spe.type_0_interrupts.enabled_check`.
    pub(super) fn drop_inputs_of_spus_taken_back(&mut self) {
        if self.held_inputs.inputs.is_empty() && self.held_inputs.sending.is_empty() {
            return;
        }
        let spes = self.hypervisor.groups().spe().enabled().enabled();
        let areas = self.spu_areas.0.iter();
        let taken_back: Vec<(u64, UnitId)> = areas
            .filter(|(spu, area)| area.was_held() && !spes.values().any(|spe| spe.spu == **spu))
            .map(|(&spu, area)| (spu, area.unit))
            .collect();
        for (spu, unit) in taken_back {
            if self.held_inputs.drop_spu(spu, unit) {
                self.undo_unshown_spu_step(spu, unit);
            }
        }
    }

    /// Notes which device lines the batch of the running commit made high or
    /// unknown. `before` holds the lines from before the batch landed.
    ///
    /// A kept line gives its event also when this batch lowers it. On the
    /// console, stores land in the order of time, so a store before the rise
    /// does not take the rise away. If the two stores change different bits, the
    /// console's line can stay low, and the event has no source in the device.
    ///
    /// # Panics
    ///
    /// Panics in a debug build when two register files share the interrupt of a
    /// line that rose. The level from before the rise would also hide the line
    /// of the other file.
    pub(super) fn note_risen_lines(&mut self, before: &[(u64, Line)]) {
        if before.is_empty() {
            return;
        }
        // Another step that ends at this tick can have raised the line already.
        let before_commit = GuestTicks::new(self.time.raw().saturating_sub(1));
        let levels = self.held_inputs.levels_before_rises(before_commit);
        let mut lines = Vec::new();
        for (&(interrupt, was), (_, line)) in before.iter().zip(self.device_lines_now()) {
            if line == was {
                continue;
            }
            self.held_inputs.note_changed_line(self.time, interrupt);
            if line != Line::Low {
                debug_assert!(
                    self.hypervisor.device_lines().files_of(interrupt) < 2,
                    "two register files share device interrupt {interrupt}, so a kept rise of one \
                     must not hide the line of the other: keep the level of each file"
                );
                let hidden = levels.iter().find(|&&(id, _)| id == interrupt);
                lines.push(RisenLine {
                    interrupt,
                    line,
                    earlier: Some(hidden.map_or(was, |&(_, level)| level)),
                });
            }
        }
        self.held_inputs.risen = (self.time, lines);
    }

    /// Ends the note of [`Self::note_risen_lines`] at the end of the commit.
    pub(super) fn forget_risen_lines(&mut self) {
        self.held_inputs.risen.1.clear();
    }

    /// The level at the runtime's time of each device line that a later step made
    /// high or unknown.
    pub(super) fn levels_before_later_rises(&self) -> Vec<(u64, Line)> {
        self.held_inputs.levels_before_rises(self.time)
    }

    /// The device lines at the runtime's time. A line that a later step made
    /// high or unknown has the level from before that step.
    pub(super) fn device_lines_at_time(&self) -> Vec<(u64, Line)> {
        let levels = self.levels_before_later_rises();
        let mut lines = self.device_lines_now();
        for (interrupt, line) in &mut lines {
            if let Some(&(_, level)) = levels.iter().find(|(id, _)| id == interrupt) {
                *line = level;
            }
        }
        lines
    }

    /// Shows the kept SPU steps that are due at the runtime's time, and hands
    /// the kept SPU interrupts and lines to the hypervisor. A hypercall keeps
    /// its own lines.
    pub(super) fn hand_over_held_interrupts(&mut self) {
        while let Some((unit, input)) = self.held_inputs.take_without_call(self.time) {
            if let Some(step) = input.spu_step {
                self.show_kept_spu_step(unit, step);
            }
            if input.spu_step.is_some() || !input.spu_interrupts.is_empty() {
                self.send_spu_interrupts(unit);
            }
            let lines = input
                .lines
                .iter()
                .map(|risen| (risen.interrupt, risen.line));
            if self.landed_refusal().is_some() || !self.raise_device_lines(unit, lines.collect()) {
                return;
            }
        }
    }

    /// Checks in a debug build that no event is due before the hypercall of
    /// the runtime's time. No handler of an interrupt call makes this test: an
    /// event that comes after the call would find another plug, bitmap or
    /// pending byte than lv1's event does.
    ///
    /// # Panics
    ///
    /// Panics in a debug build when an event is due.
    pub(super) fn assert_no_event_before_call(&self) {
        debug_assert!(
            self.next_guest_event_time()
                .is_none_or(|event| event > self.time),
            "a hypercall of tick {} comes before an event that is due at {:?}",
            self.time.raw(),
            self.next_guest_event_time()
        );
    }

    /// Hands the first kept hypercall that is due at the runtime's time to the
    /// hypervisor, with the work that follows a hypercall in a commit.
    ///
    /// The entry leaves the list first, so a refusal does not keep it.
    pub(super) fn hand_over_held_call(&mut self) {
        let Some(key) = self.held_inputs.first_call(self.time) else {
            return;
        };
        // An event of this pass can have woken a unit whose clock still gives
        // the tick at which it parked.
        self.registry.sync_clocks(self.time);
        self.assert_input_in_order();
        self.assert_no_event_before_call();
        self.hand_over_call_of(key);
    }

    fn hand_over_call_of(&mut self, key: (GuestTicks, UnitId)) {
        let Some(input) = self.held_inputs.inputs.remove(&key) else {
            return;
        };
        let (_, unit) = key;
        let Some(call) = input.call else {
            return;
        };
        // The handler can read a register whose value moves with guest time.
        self.memory.set_register_tick(RegisterTick(self.time.raw()));
        self.answer_hypercall(&call, unit);
        self.find_segment_commands();
        self.follow_spu_areas(unit, true);
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(self.time);
        if self.landed_refusal().is_some() {
            return;
        }
        // A step that ended after the call can have lowered a line of the
        // call's own step already.
        let mut lines = self.device_lines_at_time();
        for (interrupt, line) in &mut lines {
            let kept = input.lines.iter().find(|kept| kept.interrupt == *interrupt);
            *line = kept.map_or(*line, |kept| kept.line);
        }
        self.raise_device_lines(unit, lines);
    }

    /// Hands over the kept hypercall of `unit`, which the scheduler chose
    /// ahead of a unit with a lower clock. Returns whether it had one.
    ///
    /// [`crate::LowestClockScheduler`] never makes such a choice. After
    /// another scheduler does, the caller sees each earlier event late.
    pub(super) fn hand_over_ahead(&mut self, unit: UnitId) -> bool {
        let mut held = self.held_inputs.inputs.iter();
        let Some(key) = held.find_map(|(&key, input)| {
            let calls = key.1 == unit && input.call.is_some();
            calls.then_some(key)
        }) else {
            return false;
        };
        let now = self.time;
        self.time = key.0;
        self.reach_masks_of_choice(key.0);
        self.input_ahead = true;
        self.hand_over_call_of(key);
        self.input_ahead = false;
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(self.time);
        self.time = now;
        true
    }
}

#[cfg(test)]
#[path = "tests/held_inputs_hash_tests.rs"]
mod hash_tests;
