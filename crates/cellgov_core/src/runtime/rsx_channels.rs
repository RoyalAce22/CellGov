//! The FIFO of each GPU context that CellGov's hypervisor made.
//!
//! `PUT`, `GET` and `REF` are words of memory. A walk reads them, runs the
//! commands from `GET` to `PUT` and stores the words again. It runs:
//! - at the end of each commit, after the batch and the events of the commit;
//! - after the events that fire outside a commit.
//!
//! So each store and each transfer that can end a wait of a channel comes
//! before a walk.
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
//! - A command takes no guest time. `GET`, `REF` and the semaphores change at
//!   the tick of the commit or of the event before the walk. On the console,
//!   `GET` first moves about 4.5 us after the store of `PUT`, and the earliest
//!   read that shows a new `REF` ends 5.3 us after it.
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
//!
//! Facts: `topic:rsx_fifo_times`, `topic:lv1.gpu.fifo_interrupts`,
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

use cellgov_effects::Effect;
use cellgov_lv1::{gpu_semaphores_real, GpuIoError, GpuState};
use cellgov_mem::lanes::{source, value_term};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv1::gpu::{gpu_fifo_words_real, GPU_CONTEXT_SLOTS, GPU_FIFO_WORDS_BYTES};
use cellgov_trace::HostWriter;

use super::spaces::AddressSpaceId;
use super::Runtime;
use crate::rsx::channel::{
    GpuChannel, GpuMethodEffect, GpuMethodRefusal, GpuQueuedMethod, GpuSemaphore,
};
use crate::rsx::method::{decode_header, NvCommandKind};

/// A transfer that landed, with the bytes that it put.
type FiredTransfer = (cellgov_dma::DmaCompletion, Option<Vec<u8>>);

/// The number of commands after which a walk stops the run. Commands that
/// jump in a circle with no wait never end.
const COMMANDS_PER_WALK: u32 = 1_000_000;

/// The channel of each GPU context, and the first command that CellGov did
/// not run.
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
}

/// The command of a GPU context that stopped the run.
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
    /// CellGov does not know what the method does.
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
    /// The GPU can read no word at the offset.
    #[error("no word at offset {offset:#x}: {error}")]
    Read {
        /// The offset in the I/O window of the context.
        offset: u32,
        /// The reason.
        #[source]
        error: GpuIoError,
    },
    /// The word is no command.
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
    /// The FIFO read too many commands in one walk.
    #[error("the walk read {COMMANDS_PER_WALK} commands and met no end")]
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

fn method_stop(queued: GpuQueuedMethod, refusal: GpuMethodRefusal) -> GpuCommandStop {
    GpuCommandStop::Method {
        subchannel: queued.subchannel,
        method: queued.method,
        argument: queued.argument,
        refusal,
    }
}

impl Runtime {
    /// The GPU command that stopped the run, or `None`. Every step after it
    /// refuses with [`crate::StepError::GpuCommandRefused`].
    pub fn refused_gpu_command(&self) -> Option<RefusedGpuCommand> {
        self.gpu.refused
    }

    /// Keeps the first stop at a command.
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
        if let Some((slot, range)) = store {
            let get = self.fifo_words(slot).map_or(0, |[_, get]| get);
            let (address, length) = (range.start().raw(), range.length());
            self.refuse_gpu_command(slot, get, GpuCommandStop::WordStore { address, length });
            return;
        }
        self.walk_gpu_channels();
    }

    /// [`Self::advance_gpu_channels`] after events that fired outside a
    /// commit, with the transfers that they landed.
    ///
    /// A unit whose reservation a command cleared gets its wake here.
    pub(super) fn advance_gpu_channels_after_events(&mut self, fired: &[FiredTransfer]) {
        if self.hypervisor.groups().gpu().regions().is_none() {
            return;
        }
        self.advance_gpu_channels(AddressSpaceId::BOOT, false, &[], fired);
        self.wake_reservation_lost_waiters();
        self.place_ppe_threads();
        self.registry.sync_clocks(self.time);
    }

    /// Starts the methods again of each channel whose FIFO words are in
    /// `writes`, the writes of a hypercall.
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

    /// Moves the channels in slot order until no one can go on.
    ///
    /// A channel whose context had no FIFO set-up stays as it is. No channel
    /// moves while lv1 holds the FIFO stopped.
    fn walk_gpu_channels(&mut self) {
        let gpu = self.hypervisor.groups().gpu();
        if gpu.device().is_some_and(|device| device.fifo_pauses != 0) {
            return;
        }
        let slots: Vec<u32> = gpu
            .controls()
            .iter()
            .filter(|(_, control)| control.fifo.is_some())
            .map(|(&slot, _)| slot)
            .collect();
        let mut commands = 0;
        loop {
            let mut moved = false;
            for &slot in &slots {
                moved |= self.walk_gpu_channel(slot, &mut commands);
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

    /// Runs methods and reads words in turn, until the oldest method waits and
    /// the FIFO can read no word.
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
        }
        channel.drop_oldest();
        Ok(true)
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
        let written = self.host_write(
            HostWriter::RsxMirror,
            AddressSpaceId::BOOT,
            range,
            &value.to_be_bytes(),
            None,
        );
        self.landed_or_stopped(
            written,
            "runtime.gpu_channel_word",
            "the FIFO words and the semaphores of a GPU context are storage",
        );
    }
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
