//! The FIFO of each GPU context that CellGov's hypervisor made.
//!
//! `PUT`, `GET` and `REF` are words of memory. A walk reads `PUT` and `GET`,
//! runs the commands from `GET` to `PUT` and stores `GET` and `REF`. It runs:
//! - at the end of each commit, after the batch and the events due by the tick
//!   of the commit;
//! - after the events of each later tick that fire in a commit or outside one,
//!   at the tick of those events; see [`Runtime::fire_later_events`].
//!
//! So each store and each transfer that can end a wait of a channel comes
//! before a walk. A command that an event releases never runs before the tick
//! of that event.
//!
//! The FIFO reads words from `GET` to `PUT` into a cache, and the channel runs
//! the methods of the cache in order. When a method waits, `GET` goes on until
//! it reaches `PUT` or the cache holds 512 methods. A program can then see
//! `GET` at `PUT` before `REF` and the semaphores change, as on the console.
//! The channel runs the words that the FIFO read, also when the program
//! stores other words behind `GET`.
//!
//! The walk differs from the console in these points, and CellGov chose each
//! rule:
//! - A command takes no guest time. The walk changes `GET`, `REF` and the
//!   semaphores with no delay after the commit or the event before it. On the
//!   console, `GET` first moves about 4.5 us after the store of `PUT`, and the
//!   earliest read that shows a new `REF` ends 5.3 us after it.
//! - The walk for an event at or before the tick of a commit runs at the tick
//!   of the commit, because the batch of the commit landed before the event
//!   fired. A command that the event releases then runs up to one step after
//!   the event.
//! - A channel looks at the semaphore of an acquire at each walk. It misses a
//!   value that a later store of the same commit replaces.
//! - The hypercall of a commit comes before the walk. When the call stops the
//!   FIFO or sets it up again, a store to `PUT` in the same commit starts no
//!   command before the call. The console can run some. When the call frees
//!   the context, the store stops the run.
//! - Two contexts that can both run a command run in the order of their
//!   slots.
//! - The FIFO reads no word while the cache is full. No capture shows how far
//!   `GET` goes on the console then.
//! - An acquire waits without limit. lv1 sets a time limit of 0x7FFFFFFF for
//!   the wait, and reports an error for a wait that passes it. No source
//!   gives the unit.
//! - The other contexts run while the channel tries a select of a writable
//!   semaphore object again. No source says whether the console lets them
//!   run then.
//! - lv1 runs a flip method in no guest time. The method waits while the clock
//!   of a runnable unit is before the turn of the method, or while an event
//!   that is due by the tick of the run did not fire. The channel runs no
//!   later method while it waits. When the last unit before the turn parks,
//!   lv1 runs the method at the turn, which is past the tick of that commit.
//!   The commands of the walk after the method then land at the turn too.
//!
//! Facts: `topic:rsx_fifo_times`, `topic:lv1.gpu.fifo_interrupts`, `topic:lv1.gpu.flips`,
//! `lv1.gpu.channel_objects.acquire_limit`,
//! `lv1.gpu.channel_objects.setup_cache`.
//!
//! Commits do not run in the order of the unit clocks, and no store waits
//! for another unit. A store to `PUT` starts the walk in its own commit, when
//! a unit with an earlier clock can still store a semaphore.
//!
//! A command that CellGov does not model stops the run; see
//! [`GpuCommandStop`]. A title that runs with no kernel has no such context.
//! Its FIFO is the one of [`crate::rsx::advance`].

use std::collections::BTreeMap;

use cellgov_diag::{Gap, System};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_lv1::{
    gpu_semaphores_real, DeviceInterruptAnswer, GpuIoError, GpuSoftwareMethod, GpuState,
};
use cellgov_mem::lanes::{source, value_term};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv1::gpu::{gpu_fifo_words_real, GPU_CONTEXT_SLOTS, GPU_FIFO_WORDS_BYTES};
use cellgov_time::GuestTicks;
use cellgov_trace::HostWriter;

use super::hypercall::{running_threads, saved_msrs};
use super::spaces::AddressSpaceId;
use super::unit_clocks::FiredEvents;
use super::Runtime;
use crate::rsx::channel::{
    GpuChannel, GpuMethodEffect, GpuMethodRefusal, GpuQueuedMethod, GpuSemaphore,
};
use crate::rsx::method::{decode_header, NvCommandKind};

/// A transfer that landed, with its inline payload if it had one.
type FiredTransfer = (cellgov_dma::DmaCompletion, Option<Vec<u8>>);

/// The number of commands after which a walk stops the run. The walks of one
/// advance to the next runnable unit count together. Commands that jump in a
/// circle never end when they wait for nothing, or only for display events.
const COMMANDS_PER_WALK: u32 = 1_000_000;

/// The channel of each GPU context, and the first refusal of a FIFO, which
/// stops the run.
#[derive(Debug, Clone, Default)]
pub(super) struct GpuChannels {
    channels: BTreeMap<u32, GpuChannel>,
    refused: Option<RefusedGpuCommand>,
}

impl GpuChannels {
    /// The channels' term of the sync-state sum.
    ///
    /// The refusal adds nothing, because it stops the run.
    pub(super) fn sync_term(&self) -> u128 {
        self.channels
            .iter()
            .map(|(&slot, channel)| value_term(source::GPU_CHANNEL, u64::from(slot), channel))
            .fold(0, u128::wrapping_add)
    }

    /// Whether a channel holds a method that lv1 runs later.
    pub(super) fn waits_for_lv1(&self) -> bool {
        let mut channels = self.channels.values();
        channels.any(|channel| channel.lv1_turn.is_some())
    }
}

/// Where and why the FIFO of a GPU context stopped the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefusedGpuCommand {
    /// The slot of the context.
    pub slot: u32,
    /// The offset of the command, which the word `GET` can lie past. For
    /// [`GpuCommandStop::Unaligned`] and [`GpuCommandStop::WordStore`], the
    /// value of `GET`.
    pub get: u32,
    /// The reason.
    pub stop: GpuCommandStop,
}

impl std::fmt::Display for RefusedGpuCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "GPU context {} at offset {:#x}: {}",
            self.slot, self.get, self.stop
        )
    }
}

/// Why CellGov does not go on with the FIFO of a GPU context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GpuCommandStop {
    /// CellGov does not run the method.
    #[error("method {method:#06x} of subchannel {subchannel} with {argument:#010x}: {refusal}")]
    Method {
        /// The subchannel.
        subchannel: u8,
        /// The method.
        method: u16,
        /// The argument.
        argument: u32,
        /// The reason.
        #[source]
        refusal: GpuMethodRefusal,
    },
    /// The FIFO gets no word at the offset.
    #[error("no word at offset {offset:#x}: {error}")]
    Read {
        /// The offset in the I/O window of the context.
        offset: u32,
        /// The reason.
        #[source]
        error: GpuIoError,
    },
    /// The word is no command, or its arguments go past the last method of a
    /// subchannel.
    #[error("the word {0:#010x} is no command")]
    Header(u32),
    /// A CALL inside a subroutine. The channel keeps one return offset.
    #[error("a CALL inside a subroutine")]
    NestedCall,
    /// A RETURN outside a subroutine.
    #[error("a RETURN outside a subroutine")]
    ReturnOutside,
    /// `PUT` or `GET` is not a multiple of 4.
    #[error("PUT {0:#x} or GET is not a multiple of 4")]
    Unaligned(u32),
    /// The FIFO read too many commands in one walk, or in the walks of one
    /// advance to the next runnable unit.
    #[error("the FIFO read {COMMANDS_PER_WALK} commands with no step between them and met no end")]
    NoEnd,
    /// The guest stored in the words of the channel with an access that
    /// CellGov does not model. It models a store of the whole word `PUT` after
    /// the first FIFO set-up of a context.
    #[error("a guest store of {length} bytes to the FIFO words at {address:#x}")]
    WordStore {
        /// The real address of the first byte.
        address: u64,
        /// The number of bytes.
        length: u64,
    },
}

impl GpuCommandStop {
    /// The part of the GPU that CellGov does not model.
    pub const fn gap(&self) -> Gap {
        const FIFO: Gap = Gap::not_modelled(System::Gpu, "the FIFO of a GPU context");
        match self {
            Self::Method { refusal, .. } => refusal.gap(),
            Self::Read { .. } => FIFO.when("it gets no word at its offset"),
            Self::Header(_) => FIFO.when("a word is no command"),
            Self::NestedCall => FIFO.when("a CALL is inside a subroutine"),
            Self::ReturnOutside => FIFO.when("a RETURN is outside a subroutine"),
            Self::Unaligned(_) => FIFO.when("PUT or GET is not a multiple of 4"),
            Self::NoEnd => FIFO.when("its commands have no end"),
            Self::WordStore { .. } => {
                FIFO.when("a store is not of the whole PUT, or comes before the set-up")
            }
        }
    }
}

fn method_stop(queued: GpuQueuedMethod, refusal: GpuMethodRefusal) -> GpuCommandStop {
    GpuCommandStop::Method {
        subchannel: queued.subchannel,
        method: queued.method,
        argument: queued.argument,
        refusal,
    }
}

impl Runtime {
    /// The refusal of a GPU FIFO that stops the run, or `None`. Every later
    /// step refuses with [`crate::StepError::GpuCommandRefused`].
    pub fn refused_gpu_command(&self) -> Option<RefusedGpuCommand> {
        self.gpu.refused
    }

    /// Keeps the first stop.
    pub(super) fn refuse_gpu_command(&mut self, slot: u32, get: u32, stop: GpuCommandStop) {
        let refused = RefusedGpuCommand { slot, get, stop };
        self.gpu.refused.get_or_insert(refused);
    }

    /// Looks for guest stores to the FIFO words, and then runs the commands
    /// that each channel can run.
    ///
    /// `effects` holds the batch of the commit for `space`, and `applied`
    /// says whether the batch landed. `fired` holds the transfers that landed
    /// since the last walk.
    pub(super) fn advance_gpu_channels(
        &mut self,
        space: AddressSpaceId,
        applied: bool,
        effects: &[Effect],
        fired: &[FiredTransfer],
    ) {
        self.advance_gpu_channels_from(space, applied, effects, fired, &mut 0);
    }

    /// [`Self::advance_gpu_channels`] for a walk that adds the commands that
    /// it reads to `commands`.
    fn advance_gpu_channels_from(
        &mut self,
        space: AddressSpaceId,
        applied: bool,
        effects: &[Effect],
        fired: &[FiredTransfer],
        commands: &mut u32,
    ) {
        self.follow_gpu_contexts();
        let closed = self.hypervisor.groups().gpu().regions().is_none();
        if closed || self.landed_refusal().is_some() {
            return;
        }
        let batch = if applied && space == AddressSpaceId::BOOT {
            effects
        } else {
            &[]
        };
        if self.stop_at_refused_word_store(batch, fired) {
            return;
        }
        let now = self.time;
        self.walk_gpu_channels(commands);
        // lv1 can run a method after `now`. A unit whose reservation a later
        // command of the walk cleared goes on at the tick of the method.
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(self.time);
        self.time = now;
        self.place_ppe_threads();
        self.registry.sync_clocks(now);
    }

    /// Stops the run at the first guest store of `batch` or `fired` to the
    /// FIFO words that CellGov does not take. Returns whether it stopped.
    fn stop_at_refused_word_store(&mut self, batch: &[Effect], fired: &[FiredTransfer]) -> bool {
        let stored = batch.iter().filter_map(|effect| match effect {
            Effect::SharedWriteIntent { range, .. } | Effect::ConditionalStore { range, .. } => {
                Some(*range)
            }
            _ => None,
        });
        let landed = fired.iter().map(|(dma, _)| dma.request().destination());
        let store = stored
            .chain(landed)
            .find_map(|range| Some((self.refused_word_store(range)?, range)));
        let Some((slot, range)) = store else {
            return false;
        };
        let get = self.fifo_words(slot).map_or(0, |[_, get]| get);
        let (address, length) = (range.start().raw(), range.length());
        self.refuse_gpu_command(slot, get, GpuCommandStop::WordStore { address, length });
        true
    }

    /// [`Self::advance_gpu_channels`] after events that fired outside a
    /// commit, with the transfers that they landed. The walk adds the commands
    /// that it reads to `commands`.
    pub(super) fn advance_gpu_channels_after_events(
        &mut self,
        fired: &[FiredTransfer],
        commands: &mut u32,
    ) {
        self.advance_gpu_channels_from(AddressSpaceId::BOOT, false, &[], fired, commands);
    }

    /// [`Self::fire_due_events`] for events after the runtime's time, with a
    /// walk of the channels at each tick that has an event. A command that an
    /// event releases then runs at the tick of that event, and before the events
    /// of the next tick.
    ///
    /// The caller fires the events due by the runtime's time and walks the
    /// channels before the call.
    pub(super) fn fire_later_events(&mut self, cap: GuestTicks) -> FiredEvents {
        if self.hypervisor.groups().gpu().regions().is_none() {
            return self.fire_due_events(cap);
        }
        let now = self.time;
        let (mut due, mut timer_due) = FiredEvents::default();
        while let Some(tick) = self.next_event_time().filter(|&tick| tick <= cap) {
            // `fire_due_events` fires nothing in these cases, so the loop ends.
            let lowest = self.registry.lowest_runnable_clock();
            if self.landed_refusal().is_some() || lowest.is_some_and(|lowest| tick > lowest) {
                break;
            }
            self.time = tick.max(now);
            let (landed, woken) = self.fire_due_events(self.time);
            self.advance_gpu_channels_after_events(&landed, &mut 0);
            due.extend(landed);
            timer_due.extend(woken);
        }
        self.time = now;
        (due, timer_due)
    }

    /// Drops the open command and the cached methods of each channel whose
    /// FIFO words are in `writes`, the writes of a hypercall.
    ///
    /// lv1 writes the words for a FIFO set-up, for a new context and for the
    /// free of a context. After the last two, the slot has no channel.
    pub(super) fn restart_gpu_channels(&mut self, writes: &[Effect]) {
        self.follow_gpu_contexts();
        for (&slot, channel) in &mut self.gpu.channels {
            let words = gpu_fifo_words_real(slot);
            let set_up = |write: &Effect| {
                matches!(write, Effect::SharedWriteIntent { range, .. }
                    if range.start().raw() == words)
            };
            if writes.iter().any(set_up) {
                channel.restart();
            }
        }
    }

    /// Drops the channel of each slot with no FIFO set-up.
    ///
    /// The free of a context, the next context in its slot and its set-up are
    /// three hypercalls. This function runs after each one, so it always sees
    /// the slot with no set-up.
    fn follow_gpu_contexts(&mut self) {
        let gpu = self.hypervisor.groups().gpu();
        self.gpu.channels.retain(|&slot, _| is_set_up(gpu, slot));
    }

    /// The slot whose FIFO words a guest store of `range` touches in a way
    /// that CellGov does not take, or `None`. A program can map the words of a
    /// slot with no context too.
    fn refused_word_store(&self, range: ByteRange) -> Option<u32> {
        let (start, end) = (range.start().raw(), range.end().raw());
        let gpu = self.hypervisor.groups().gpu();
        (0..GPU_CONTEXT_SLOTS).find(|&slot| {
            let words = gpu_fifo_words_real(slot);
            // A transfer of size 0 stores no byte.
            let touches = !range.is_empty() && start < words + GPU_FIFO_WORDS_BYTES && end > words;
            touches && !((start, end) == (words, words + 4) && is_set_up(gpu, slot))
        })
    }

    /// Whether a flip can still complete with no step of a unit:
    /// - a flip waits for the next display event;
    /// - a method waits for lv1 and no pause holds the FIFO. The method can
    ///   queue a flip.
    pub(super) fn gpu_goes_on(&self) -> bool {
        let gpu = self.hypervisor.groups().gpu();
        gpu.flip_waits_for_display_event() || self.gpu.waits_for_lv1() && !fifo_is_paused(gpu)
    }

    /// Moves the channels in slot order until none can go on, and adds the
    /// number of commands that the FIFOs read to `commands`.
    ///
    /// The walk skips a context with no FIFO set-up. No channel moves while
    /// lv1 holds the FIFO stopped.
    fn walk_gpu_channels(&mut self, commands: &mut u32) {
        let gpu = self.hypervisor.groups().gpu();
        if fifo_is_paused(gpu) {
            return;
        }
        let slots: Vec<u32> = gpu
            .controls()
            .iter()
            .filter(|(_, control)| control.fifo.is_some())
            .map(|(&slot, _)| slot)
            .collect();
        loop {
            let mut moved = false;
            for &slot in &slots {
                moved |= self.walk_gpu_channel(slot, commands);
                if self.landed_refusal().is_some() {
                    return;
                }
            }
            if !moved {
                return;
            }
        }
    }

    /// Moves the channel in `slot` as far as it can go, and adds the number of
    /// commands that its FIFO read to `commands`. Returns whether it moved.
    fn walk_gpu_channel(&mut self, slot: u32, commands: &mut u32) -> bool {
        let Some([put, start]) = self.fifo_words(slot) else {
            return false;
        };
        let channels = &mut self.gpu.channels;
        let waits = |channel: &GpuChannel| channel.oldest().is_some();
        if put == start && !channels.get(&slot).is_some_and(waits) {
            return false;
        }
        if !(put | start).is_multiple_of(4) {
            self.refuse_gpu_command(slot, start, GpuCommandStop::Unaligned(put));
            return false;
        }
        let mut channel = channels.remove(&slot).unwrap_or_default();
        let mut get = start;
        let moved = self.move_gpu_channel(slot, &mut channel, put, &mut get, commands);
        self.gpu.channels.insert(slot, channel);
        if get != start {
            self.store_gpu_word(gpu_fifo_words_real(slot) + 4, get);
        }
        moved.unwrap_or_else(|(command, stop)| {
            self.refuse_gpu_command(slot, command, stop);
            true
        })
    }

    /// Runs methods and reads words in turn, until no method can run and the
    /// FIFO can read no word.
    ///
    /// # Errors
    ///
    /// Returns the offset of the command with the stop.
    fn move_gpu_channel(
        &mut self,
        slot: u32,
        channel: &mut GpuChannel,
        put: u32,
        get: &mut u32,
        commands: &mut u32,
    ) -> Result<bool, (u32, GpuCommandStop)> {
        let mut moved = false;
        while self.unsettled_host_write.is_none() {
            let ran = self.run_oldest_gpu_method(slot, channel)?;
            let mut next = None;
            if *get != put && channel.has_room() {
                next = self
                    .read_gpu_command_word(slot, channel, *get, commands)
                    .map_err(|stop| (channel.open_command().unwrap_or(*get), stop))?;
            }
            if !ran && next.is_none() {
                break;
            }
            *get = next.unwrap_or(*get);
            moved = true;
        }
        Ok(moved)
    }

    /// Reads the word at `get` into `channel`, and returns the next `GET`.
    ///
    /// Returns `None` for a jump to itself. It is the wait that a driver
    /// patches later.
    fn read_gpu_command_word(
        &self,
        slot: u32,
        channel: &mut GpuChannel,
        get: u32,
        commands: &mut u32,
    ) -> Result<Option<u32>, GpuCommandStop> {
        let word = self.fifo_word(slot, get)?;
        if channel.open_command().is_some() {
            channel
                .queue(word)
                .map_err(|queued| method_stop(queued, GpuMethodRefusal::UnmodelledChannelMethod))?;
            return Ok(Some(get + 4));
        }
        if *commands >= COMMANDS_PER_WALK {
            return Err(GpuCommandStop::NoEnd);
        }
        *commands += 1;
        let header = decode_header(word);
        match header.kind {
            NvCommandKind::Jump { offset } | NvCommandKind::NewJump { offset } => {
                Ok((offset != get).then_some(offset))
            }
            NvCommandKind::Call { offset } => {
                if channel.subroutine.is_some() {
                    return Err(GpuCommandStop::NestedCall);
                }
                channel.subroutine = Some(get + 4);
                Ok(Some(offset))
            }
            NvCommandKind::Return => {
                let back = channel.subroutine.take();
                back.map(Some).ok_or(GpuCommandStop::ReturnOutside)
            }
            NvCommandKind::Malformed { raw } => Err(GpuCommandStop::Header(raw)),
            NvCommandKind::Increment | NvCommandKind::NonIncrement => {
                if !channel.start_command(get, header) {
                    return Err(GpuCommandStop::Header(word));
                }
                Ok(Some(get + 4))
            }
        }
    }

    /// Runs the oldest method of the cache of `channel`. Returns whether it
    /// ran. A method that waits or fails stays the oldest one.
    ///
    /// # Errors
    ///
    /// Returns the offset of the command with the stop.
    fn run_oldest_gpu_method(
        &mut self,
        slot: u32,
        channel: &mut GpuChannel,
    ) -> Result<bool, (u32, GpuCommandStop)> {
        let Some(queued) = channel.oldest() else {
            return Ok(false);
        };
        let effect = channel
            .run_method(queued.subchannel, queued.method, queued.argument)
            .map_err(|refusal| (queued.command, method_stop(queued, refusal)))?;
        match effect {
            GpuMethodEffect::None => {}
            GpuMethodEffect::Reference(value) => {
                self.store_gpu_word(gpu_fifo_words_real(slot) + 8, value);
            }
            GpuMethodEffect::Release(semaphore, value) => {
                if let Some(at) = semaphore_real(slot, semaphore) {
                    self.store_gpu_word(at, value);
                }
            }
            GpuMethodEffect::Acquire(semaphore, value) => {
                let held = semaphore_real(slot, semaphore).and_then(|at| self.gpu_word(at));
                if held != Some(value) {
                    return Ok(false);
                }
            }
            GpuMethodEffect::Fails => return Ok(false),
            GpuMethodEffect::RunByLv1 => {
                let turn = *channel.lv1_turn.get_or_insert(self.time);
                // A unit whose reservation an earlier command of the walk
                // cleared goes on at the tick of that command.
                self.wake_reservation_lost_waiters();
                self.registry.sync_clocks(self.time);
                let Some(tick) = self.settled_tick(turn) else {
                    return Ok(false);
                };
                self.run_method_in_lv1(slot, queued, tick)
                    .map_err(|refusal| (queued.command, method_stop(queued, refusal)))?;
                channel.lv1_turn = None;
            }
        }
        channel.drop_oldest();
        Ok(true)
    }

    /// The tick at which lv1 runs a method that got its turn at `turn`. The
    /// value is `None` when a runnable clock is before `turn`, or when an
    /// event that is due by the tick did not fire.
    ///
    /// The tick is the later one of `turn` and the latest tick up to the
    /// runtime's time that every runnable clock has reached. It can be past
    /// the runtime's time, because a unit can park before `turn` when each
    /// other unit is parked or not before `turn`.
    fn settled_tick(&self, turn: GuestTicks) -> Option<GuestTicks> {
        let lowest = self.registry.lowest_runnable_clock();
        if lowest.is_some_and(|lowest| lowest < turn) {
            return None;
        }
        let reached = lowest.map_or(self.time, |lowest| lowest.min(self.time));
        let tick = reached.max(turn);
        let due = self.next_event_time().is_some_and(|event| event <= tick);
        (!due).then_some(tick)
    }

    /// Runs the method `queued` of lv1's own object at `tick`, and applies
    /// lv1's answer. When `tick` is past the runtime's time, the rest of the
    /// walk runs at `tick`, so lv1 runs no later method of the walk before it.
    ///
    /// lv1 reads each interrupt mask as it was at `tick`; see
    /// [`super::mask_stores`].
    ///
    /// # Panics
    ///
    /// Panics in a debug build when the answer carries an effect that is not
    /// a write.
    fn run_method_in_lv1(
        &mut self,
        slot: u32,
        queued: GpuQueuedMethod,
        tick: GuestTicks,
    ) -> Result<(), GpuMethodRefusal> {
        self.reach_masks(tick);
        let method = GpuSoftwareMethod {
            slot,
            method: queued.method,
            argument: queued.argument,
            // No unit makes the writes. They name the unit that ran last.
            unit: self.last_scheduled_unit.unwrap_or(UnitId::new(0)),
            tick,
            time_base: self.time_base,
        };
        let msrs = saved_msrs(&self.registry);
        let paused = self.hypervisor.groups().interrupt().paused();
        let running = running_threads(&self.registry, paused, tick, self.time_base);
        let answer = self
            .hypervisor
            .run_gpu_method(&method, &self.memory, &msrs, &running)?;
        // Each part of the answer is work to apply, so the pattern names each.
        let DeviceInterruptAnswer {
            effects,
            resumed,
            interrupted,
        } = answer;
        for effect in &effects {
            let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
                debug_assert!(false, "the answer to a flip method carries {effect:?}");
                continue;
            };
            self.store_gpu_bytes(HostWriter::Hypervisor, *range, bytes.bytes());
        }
        // A thread that the method wakes goes on at the tick of the method.
        let now = std::mem::replace(&mut self.time, tick);
        for resume in &resumed {
            self.resume_paused_thread(resume);
        }
        for interrupt in &interrupted {
            self.interrupt_running_thread(interrupt);
        }
        self.wake_reservation_lost_waiters();
        self.registry.sync_clocks(tick);
        self.time = now.max(tick);
        Ok(())
    }

    /// `PUT` and `GET` of the channel in `slot`, or `None` when the memory
    /// holds no FIFO words.
    fn fifo_words(&self, slot: u32) -> Option<[u32; 2]> {
        let words = gpu_fifo_words_real(slot);
        Some([self.gpu_word(words)?, self.gpu_word(words + 4)?])
    }

    /// The word at `offset` in the I/O window of the context in `slot`.
    fn fifo_word(&self, slot: u32, offset: u32) -> Result<u32, GpuCommandStop> {
        let gpu = self.hypervisor.groups().gpu();
        gpu.io_read_real(slot, offset, self.hypervisor.memory())
            .and_then(|at| self.gpu_word(at).ok_or(GpuIoError::NoStorage))
            .map_err(|error| GpuCommandStop::Read { offset, error })
    }

    fn gpu_word(&self, at: u64) -> Option<u32> {
        let range = ByteRange::new(GuestAddr::new(at), 4)?;
        let word = self.memory.read(range)?.first_chunk().copied()?;
        Some(u32::from_be_bytes(word))
    }

    fn store_gpu_word(&mut self, at: u64, value: u32) {
        let Some(range) = ByteRange::new(GuestAddr::new(at), 4) else {
            return;
        };
        self.store_gpu_bytes(HostWriter::RsxMirror, range, &value.to_be_bytes());
    }

    fn store_gpu_bytes(&mut self, writer: HostWriter, range: ByteRange, bytes: &[u8]) {
        let written = self.host_write(writer, AddressSpaceId::BOOT, range, bytes, None);
        self.landed_or_stopped(
            written,
            "runtime.gpu_channel_word",
            "the words that the walk of a GPU context writes, lv1's too, are storage",
        );
    }
}

/// Whether lv1 holds the FIFO of each context stopped.
fn fifo_is_paused(gpu: &GpuState) -> bool {
    gpu.device().is_some_and(|device| device.fifo_pauses != 0)
}

/// Whether the context in `slot` had a FIFO set-up.
fn is_set_up(gpu: &GpuState, slot: u32) -> bool {
    let control = gpu.controls().get(&slot);
    control.is_some_and(|control| control.fifo.is_some())
}

/// The real address of `semaphore` for the context in `slot`.
fn semaphore_real(slot: u32, semaphore: GpuSemaphore) -> Option<u64> {
    gpu_semaphores_real(slot, semaphore.area).map(|area| area + u64::from(semaphore.offset))
}

#[cfg(test)]
#[path = "tests/rsx_channels_tests.rs"]
mod tests;
