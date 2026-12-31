//! The flips of the display heads: the two flip operations of
//! `gpu_context_attribute`, and how lv1 completes a flip.
//!
//! A flip in flip mode 2 or 4 completes at the next display event of its
//! head. In the modes 1 and 3, lv1 sets a timer, and the flip completes when
//! the timer ends. A flip that waits for no timer stays in lv1 until lv1's
//! flip function runs: in the call for mode 1, and at the display event for
//! the other modes.
//!
//! Facts: `topic:lv1.gpu.flips`.

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::gpu::*;
use cellgov_ps3_abi::lv2::rsx::driver_info::{DRIVER_QUEUE_PENDING, FLIP_DONE};
use cellgov_time::{tb_to_ticks, GuestTicks};

use super::attribute::{low, OperationError, Target, REFUSED};
use super::display_frequency::blank_missed;
use super::{display_event, storage, GpuChange, GpuDevice, GpuState};
use crate::answer::UnmodelledError;
use crate::request::HypercallRequest;

/// The guest time that a flip timer runs.
const TIMER: GuestTicks = GuestTicks::new(tb_to_ticks(GPU_FLIP_TIMER_TIME_BASE, 1));

/// A flip that reads the scan position of the head.
const FLIP_CHECK: UnmodelledError = UnmodelledError::new(
    "a flip in flip mode 1 or 3 of a head whose flip check is on: the length of the timer depends \
     on GPU register 0x600808, the scan position of the head",
);

/// A flip timer of a head whose output shows no video mode.
const NO_VIDEO_MODE: UnmodelledError = UnmodelledError::new(
    "a flip in flip mode 1 or 3 of a head that got its flip mode on an output with no video mode: \
     the length of the timer comes from the display registers of that output",
);

/// A flip that lv1 can mark as late.
const LATE_FLIP: UnmodelledError = UnmodelledError::new(
    "a flip in flip mode 2 after a vertical blank with no display event: bits 12 and 13 of GPU \
     register 0x600808, the scan position of the output, decide which display event completes it",
);

/// A flip while a display event or the end of a flip timer is due.
pub(super) const EVENT_DUE_BEFORE_FLIP: UnmodelledError = UnmodelledError::new(
    "a gpu_context_attribute operation 0x102, a flip, after the time of a display event or of the \
     end of a flip timer that CellGov did not give yet: lv1 handles that event before the call",
);

/// A queued flip while a display event or the end of a flip timer is due.
pub(super) const EVENT_DUE_BEFORE_QUEUE: UnmodelledError = UnmodelledError::new(
    "a gpu_context_attribute operation 0x103, a queued flip, after the time of a display event or \
     of the end of a flip timer that CellGov did not give yet: lv1 handles that event before the \
     call",
);

/// The flip state that lv1 keeps for one display head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuHeadFlip {
    /// The offset in the GPU's local memory that lv1's flip function shows
    /// next, or [`GPU_FLIP_NONE`].
    pub next: u32,
    /// The value of `next` at the last flip operation, which a completed
    /// flip records. It is [`GPU_FLIP_NONE`] before the first one.
    pub requested: u32,
    /// Whether a flip completes when the next flip timer ends.
    pub waits_for_timer: bool,
    /// The guest time at which the head's flip timer ends.
    pub timer: Option<GuestTicks>,
    /// The output that the head had when lv1 last set its flip mode. The
    /// display registers of that output gave the length of the timer.
    pub timed_output: u32,
}

/// The flip that a head has in its queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuQueuedFlip {
    /// The slot of the context that queued the flip, or `None` when no
    /// context did or after a free of that context.
    pub slot: Option<u32>,
    /// The buffer id, which lv1 does not check.
    pub buffer: u32,
}

/// The flip state of the GPU. The default value is the state after a GPU
/// open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuFlips {
    /// The display heads.
    pub heads: [GpuHeadFlip; GPU_HEADS],
    /// The queued flips. lv1 takes a head number up to 7 there.
    pub queued: [GpuQueuedFlip; GPU_FLIP_STATUS_WORDS],
}

impl Default for GpuFlips {
    fn default() -> Self {
        Self {
            heads: GPU_DISPLAY_OUTPUTS_AT_OPEN.map(|timed_output| GpuHeadFlip {
                next: GPU_FLIP_NONE,
                requested: GPU_FLIP_NONE,
                waits_for_timer: false,
                timer: None,
                timed_output,
            }),
            queued: [GpuQueuedFlip {
                slot: None,
                buffer: GPU_FLIP_NONE,
            }; GPU_FLIP_STATUS_WORDS],
        }
    }
}

/// Fields 1 to 6 hold the next offset, the requested offset, the wait for
/// the timer, the presence and the time of the timer, and the timed output
/// of each head by its index. Fields 7 and 8 hold the slot plus 1 and the
/// buffer id of each queued flip.
impl LaneValue for GpuFlips {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        for (index, head) in (0..).zip(&self.heads) {
            lanes.lane(1, index, u64::from(head.next));
            lanes.lane(2, index, u64::from(head.requested));
            lanes.lane(3, index, u64::from(head.waits_for_timer));
            lanes.lane(4, index, u64::from(head.timer.is_some()));
            lanes.lane(5, index, head.timer.map_or(0, GuestTicks::raw));
            lanes.lane(6, index, u64::from(head.timed_output));
        }
        for (index, queued) in (0..).zip(&self.queued) {
            lanes.lane(7, index, queued.slot.map_or(0, |slot| u64::from(slot) + 1));
            lanes.lane(8, index, u64::from(queued.buffer));
        }
    }
}

/// What lv1 records for a completed flip in the block of its head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuFlipRecord {
    /// The time base at the completion.
    pub time_base: u64,
    /// The offset of the last flip operation in the GPU's local memory.
    pub offset: u32,
    /// The queued buffer id of the head.
    pub buffer: u32,
    /// The handle of the context that queued the buffer, or
    /// [`GPU_FLIP_NONE`].
    pub context: u32,
}

/// What a run of lv1's flip function did.
enum Ran {
    /// The head has no flip.
    Nothing,
    /// lv1 set the flip timer of the head.
    Timer,
    /// The flip is complete.
    Completed,
}

impl GpuFlips {
    /// The guest time at which the next flip timer ends, if one runs.
    pub fn next_timer(&self) -> Option<GuestTicks> {
        self.heads.iter().filter_map(|head| head.timer).min()
    }

    /// Runs lv1's flip function for `head` at `tick`.
    ///
    /// Facts: `lv1.gpu.flips.function`.
    fn run(
        &mut self,
        head: usize,
        state: &GpuState,
        tick: GuestTicks,
    ) -> Result<Ran, UnmodelledError> {
        let flip = &mut self.heads[head];
        if flip.next == GPU_FLIP_NONE {
            return Ok(Ran::Nothing);
        }
        let mode = state
            .device()
            .map_or(GPU_FLIP_MODE_AT_OPEN, |gpu| gpu.heads[head].flip_mode);
        if gpu_flip_mode_sets_timer(mode) {
            if state.display().is_some_and(|gpu| gpu.flip_checks[head]) {
                return Err(FLIP_CHECK);
            }
            if flip.timed_output != GPU_DRIVEN_OUTPUT {
                return Err(NO_VIDEO_MODE);
            }
            flip.next = GPU_FLIP_NONE;
            flip.waits_for_timer = true;
            flip.timer = tick.checked_add(TIMER);
            return Ok(Ran::Timer);
        }
        flip.next = GPU_FLIP_NONE;
        Ok(Ran::Completed)
    }

    /// Takes the queued flips of the context in slot `slot` out of the
    /// queue.
    ///
    /// Facts: `lv1.gpu.flips.free`.
    pub(super) fn free_context(&mut self, slot: u32) {
        for queued in &mut self.queued {
            if queued.slot == Some(slot) {
                *queued = GpuQueuedFlip {
                    slot: None,
                    buffer: GPU_FLIP_FREED_BUFFER,
                };
            }
        }
    }

    /// The record of a flip of `head` that completes at `time_base`.
    fn record(&self, head: usize, time_base: u64) -> GpuFlipRecord {
        let queued = self.queued[head];
        GpuFlipRecord {
            time_base,
            offset: self.heads[head].requested,
            buffer: queued.buffer,
            // A context handle is a word.
            context: queued
                .slot
                .map_or(GPU_FLIP_NONE, |slot| gpu_context_handle(slot) as u32),
        }
    }
}

/// Adds the change of the flip status word of `head` that `word` gives, for
/// each context.
fn set_status(
    head: usize,
    word: impl Fn(u32) -> u32,
    state: &GpuState,
    memory: &GuestMemory,
    changes: &mut Vec<GpuChange>,
) -> Result<(), UnmodelledError> {
    for (&slot, control) in state.controls() {
        let kept = control.flip_status[head];
        let old = storage::flip_status_word(memory, slot, head)?.unwrap_or(kept);
        changes.push(GpuChange::FlipStatusSet {
            slot,
            index: head,
            word: word(old),
        });
    }
    Ok(())
}

/// Adds what lv1 writes for each context when a flip of `head` completes,
/// and the cause of the completion.
///
/// Facts: `lv1.gpu.flips.completion`, `lv1.gpu.flips.label`.
fn complete(
    head: usize,
    flips: &GpuFlips,
    time_base: u64,
    state: &GpuState,
    memory: &GuestMemory,
    done: &mut Done,
) -> Result<(), UnmodelledError> {
    let word = |old| (old | FLIP_DONE) & !DRIVER_QUEUE_PENDING;
    set_status(head, word, state, memory, &mut done.changes)?;
    let flip = flips.record(head, time_base);
    for &slot in state.contexts().keys() {
        let completed = GpuChange::FlipCompleted { slot, head, flip };
        done.changes.push(completed);
    }
    done.causes.push(GPU_CAUSE_FLIP_COMPLETE + head as u32);
    Ok(())
}

/// The changes of a step of lv1's flips, and the interrupt causes that it
/// raises, in lv1's order.
#[derive(Default)]
pub(super) struct Done {
    pub(super) changes: Vec<GpuChange>,
    pub(super) causes: Vec<u32>,
}

/// What lv1's flip function does at a display event of `head`.
///
/// lv1 completes a flip that it marked as late one display event later
/// [OFW-4.93 lv1 a:0x224A28-0x224A4C]. The model refuses each flip that lv1
/// can mark, so it needs no mark.
pub(super) fn at_display_event(
    head: usize,
    tick: GuestTicks,
    time_base: u64,
    state: &GpuState,
    memory: &GuestMemory,
) -> Result<Done, UnmodelledError> {
    let mut flips = state.flips().clone();
    let mut done = Done::default();
    match flips.run(head, state, tick)? {
        Ran::Nothing => {
            let word = |old| old & !DRIVER_QUEUE_PENDING;
            set_status(head, word, state, memory, &mut done.changes)?;
        }
        Ran::Timer => {}
        Ran::Completed => complete(head, &flips, time_base, state, memory, &mut done)?,
    }
    done.changes.push(GpuChange::FlipsSet(flips));
    Ok(done)
}

/// What lv1 does when a flip timer ends at `tick`. The flip of each head
/// that waits for a timer completes, for the timer of either head.
///
/// Facts: `lv1.gpu.flips.timer_end`.
pub(super) fn at_timer_end(
    tick: GuestTicks,
    time_base: u64,
    state: &GpuState,
    memory: &GuestMemory,
) -> Result<Done, UnmodelledError> {
    let mut flips = state.flips().clone();
    let mut done = Done::default();
    for head in 0..GPU_HEADS {
        let flip = &mut flips.heads[head];
        flip.timer = flip.timer.filter(|&end| end > tick);
        if std::mem::take(&mut flip.waits_for_timer) {
            complete(head, &flips, time_base, state, memory, &mut done)?;
        }
    }
    done.changes.push(GpuChange::FlipsSet(flips));
    Ok(done)
}

/// The answer of a flip operation.
pub(super) struct FlipAnswer {
    pub(super) r3: u64,
    pub(super) changes: Vec<GpuChange>,
    /// The irq outlets that lv1 signals.
    pub(super) signalled: Vec<u64>,
}

/// Runs a flip operation on the context `target`.
///
/// # Errors
///
/// lv1 fails the call when the head in r5 is out of range. The call is a
/// refusal in these cases:
/// - the state does not hold the flip status words or the memory allocation
///   that the call needs;
/// - a device owns a byte of a driver info block that the call reads;
/// - no source gives the length of the flip timer;
/// - the call flips in flip mode 2 after a vertical blank with no display
///   event;
/// - an event is due, and r5 names a display head; see
///   [`display_event::no_event_is_due`].
pub(super) fn operation(
    operation: u32,
    request: &HypercallRequest,
    target: &Target<'_>,
    device: &GpuDevice,
) -> Result<FlipAnswer, OperationError> {
    if operation == GPU_ATTRIBUTE_QUEUE_FLIP {
        queue(request, target)
    } else {
        flip(request, target, device)
    }
}

/// Queues a flip of a display buffer: the low word of r5 is the head, and
/// the low word of r6 the buffer id. lv1 does not check the id, so an id
/// that names no buffer gets 0.
///
/// Facts: `lv1.gpu.flips.queue`.
fn queue(request: &HypercallRequest, target: &Target<'_>) -> Result<FlipAnswer, OperationError> {
    let head = low(request.r(5)) as usize;
    let buffer = low(request.r(6));
    let control = target.control()?;
    let kept = *control.flip_status.get(head).ok_or(REFUSED)?;
    // An event reads and writes only the entries of the display heads.
    if head < GPU_HEADS {
        display_event::no_event_is_due(target.state, request.tick, EVENT_DUE_BEFORE_QUEUE)?;
    }
    let old = storage::flip_status_word(target.storage, target.slot, head)?.unwrap_or(kept);
    // The shift takes the low 6 bits of the id.
    let bit = 1_u32.checked_shl(buffer & 0x3F).unwrap_or(0);
    let mut flips = target.state.flips().clone();
    flips.queued[head] = GpuQueuedFlip {
        slot: Some(target.slot),
        buffer,
    };
    Ok(FlipAnswer {
        r3: 0,
        changes: vec![
            GpuChange::FlipStatusSet {
                slot: target.slot,
                index: head,
                word: old | DRIVER_QUEUE_PENDING | bit,
            },
            GpuChange::FlipsSet(flips),
        ],
        signalled: Vec::new(),
    })
}

/// The offset in the GPU's local memory of the display buffer that the r6
/// `name` of a flip of `head` names, or `None` when it names none.
///
/// lv1 needs the context that `name` gives for a queued buffer too, but it
/// takes the buffer of the context that queued it.
fn named_buffer(
    name: u32,
    head: usize,
    target: &Target<'_>,
) -> Result<Option<u32>, OperationError> {
    let Some(named) = target.of_slot((name >> 8) & 0xFF) else {
        return Ok(None);
    };
    let (owner, id) = match name & 0xF {
        GPU_FLIP_QUEUED_BUFFER => {
            let queued = target.state.flips().queued[head];
            let Some(owner) = queued.slot.and_then(|slot| target.of_slot(slot)) else {
                return Ok(None);
            };
            (owner, queued.buffer)
        }
        id => (named, id),
    };
    let buffer = owner.control()?.display_buffers.get(id as usize);
    let Some(buffer) = buffer.copied().flatten() else {
        return Ok(None);
    };
    Ok(Some(owner.memory()?.start.wrapping_add(buffer.offset)))
}

/// Flips a display head: the low word of r5 is the head. The low word of r6
/// is an offset in the memory allocation of the context, which lv1 does not
/// check, or names a display buffer; see [`GPU_FLIP_NAMES_BUFFER`].
///
/// A flip that names no buffer raises the cause and sets the pending bits
/// too. It shows the offset that an earlier flip left, if any.
///
/// lv1 runs its flip function in the call for flip mode 1. For the modes 3
/// and 4, the call fails after it did its work, and the next display event
/// of the head runs the flip function.
///
/// # Errors
///
/// A flip in flip mode 2 of a head that shows the driven output is a refusal
/// when a vertical blank came, or can have come, since lv1 last handled a
/// display event of the output.
///
/// Facts: `topic:lv1.gpu.flips`.
fn flip(
    request: &HypercallRequest,
    target: &Target<'_>,
    device: &GpuDevice,
) -> Result<FlipAnswer, OperationError> {
    let head = low(request.r(5)) as usize;
    let mode = device.heads.get(head).ok_or(REFUSED)?.flip_mode;
    display_event::no_event_is_due(target.state, request.tick, EVENT_DUE_BEFORE_FLIP)?;
    let argument = low(request.r(6));
    let offset = if argument & GPU_FLIP_NAMES_BUFFER == 0 {
        Some(target.memory()?.start.wrapping_add(argument))
    } else {
        named_buffer(argument, head, target)?
    };
    let state = target.state;
    let mut flips = state.flips().clone();
    let next = offset.unwrap_or(flips.heads[head].next);
    flips.heads[head].next = next;
    flips.heads[head].requested = next;
    let output = state.display().map(|display| display.outputs[head]);
    if mode == GPU_FLIP_MODE_DISPLAY_EVENT
        && output == Some(GPU_DRIVEN_OUTPUT)
        && blank_missed(state, request.tick)
    {
        return Err(LATE_FLIP.into());
    }
    let mut pending = true;
    if mode == GPU_FLIP_MODE_TIMER {
        // With no flip, the function clears the pending bits again.
        pending = !matches!(flips.run(head, state, request.tick)?, Ran::Nothing);
    }
    let word = |old| {
        if pending {
            old | DRIVER_QUEUE_PENDING
        } else {
            old & !DRIVER_QUEUE_PENDING
        }
    };
    let mut changes = Vec::new();
    set_status(head, word, state, target.storage, &mut changes)?;
    changes.push(GpuChange::FlipsSet(flips));
    let causes = [GPU_CAUSE_FLIP_REQUEST + head as u32];
    let (storage, masks) = (target.storage, target.masks);
    let signalled = display_event::raise_causes(&causes, state, storage, masks, &mut changes)?;
    let succeeds = matches!(mode, GPU_FLIP_MODE_TIMER | GPU_FLIP_MODE_DISPLAY_EVENT);
    Ok(FlipAnswer {
        r3: if succeeds {
            0
        } else {
            GPU_CONTEXT_ATTRIBUTE_R3
        },
        changes,
        signalled,
    })
}

#[cfg(test)]
#[path = "tests/flip_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/flip_tests.rs"]
mod tests;
