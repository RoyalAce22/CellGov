//! lv1's interrupt handler for a display head: the display event that comes
//! once in each period.
//!
//! The video mode gives the events until a call sets another frequency. The
//! first context starts them, and the first event comes one period after that
//! call. No source gives the phase of the console's display, so this phase is
//! a choice of CellGov.
//!
//! The events stop when the partition holds no context and no flip waits for
//! an event, because an event then writes nothing. The free of the last
//! context can stop them, or a later event that takes the last waiting flip.
//!
//! Facts: `topic:lv1.gpu.display_event`, `topic:lv1.gpu.interrupt_causes`.

use std::collections::BTreeSet;

use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::ppu::PPU_TIME_BASE_ORIGIN;
use cellgov_ps3_abi::lv1::gpu::{
    GPU_CONTEXT_CAUSES_MASKED, GPU_DISPLAY_PERIOD_TIME_BASE, GPU_DRIVEN_OUTPUT,
    GPU_DRIVER_INFO_BYTES, GPU_DRIVER_INFO_CAUSES, GPU_DRIVER_INFO_CAUSE_MASK, GPU_FLIP_NONE,
    GPU_HEADS, GPU_HEAD_BLOCK, GPU_HEAD_EVENTS,
};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv2::rsx::driver_info::HEAD_STRIDE;
use cellgov_time::{tb_to_ticks, ticks_to_tb, GuestTicks};

use super::display_frequency::{after_event, at_first_context};
use super::flip::{self, Done};
use super::{storage, GpuChange, GpuContext, GpuState, GPU_LV1_AREA_BASE};
use crate::answer::{HypercallAnswer, HypercallRefusal, UnmodelledError};
use crate::device_interrupt::DeviceInterruptAnswer;
use crate::external::wake_returns;
use crate::group::interrupt::mask_history::MaskHistory;
use crate::group::interrupt::raise::{self, Caller, RaiseOrigin, RaiseState};
use crate::group::interrupt::{InterruptChange, InterruptGroupState};
use crate::group::state::{GroupStates, StateChange};
use crate::interprocessor::RunningThreads;
use crate::return_path::SavedMsrs;

/// The guest time from one display event to the next.
pub(super) const PERIOD: GuestTicks = GuestTicks::new(tb_to_ticks(GPU_DISPLAY_PERIOD_TIME_BASE, 1));

/// The display event or the end of a flip timer that is due, as the runtime
/// gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayEvent {
    /// The unit that the event's memory writes carry.
    pub unit: UnitId,
    /// The guest time of the event.
    pub tick: GuestTicks,
    /// The highest time base that any unit read before the event.
    pub time_base: u64,
}

/// The changes that start the display events for a context that a call makes
/// at `tick`. The list is empty when the events run.
pub(super) fn start(state: &GpuState, tick: GuestTicks) -> Vec<GpuChange> {
    let video_mode = state
        .next_video_blank()
        .is_none()
        .then(|| GpuChange::DisplayEventDue(tick.checked_add(PERIOD)));
    let frequency = at_first_context(state, tick);
    video_mode.into_iter().chain(frequency).collect()
}

/// Fails with `missing`, the refusal of a call at `tick`, when a display event
/// or the end of a flip timer is due by `tick`.
///
/// The runtime holds such an event back while the clock of another runnable
/// unit is before it. lv1 handles the event before the call, and CellGov would
/// handle it after the call.
///
/// Before a GPU call changes one of these, it calls this function or
/// [`no_display_event_is_due`]:
/// - the contexts;
/// - the flips;
/// - the flip status words;
/// - the labels of the heads;
/// - the settings of the heads that the event reads.
pub(super) fn no_event_is_due(
    state: &GpuState,
    tick: GuestTicks,
    missing: UnmodelledError,
) -> Result<(), UnmodelledError> {
    if state.flips().next_timer().is_some_and(|end| end <= tick) {
        return Err(missing);
    }
    no_display_event_is_due(state, tick, missing)
}

/// [`no_event_is_due`] for a call whose change only a display event reads.
///
/// The end of a flip timer reads no flip mode and no flip check
/// [OFW-4.93 lv1 a:0x2245F4-0x224828].
pub(super) fn no_display_event_is_due(
    state: &GpuState,
    tick: GuestTicks,
    missing: UnmodelledError,
) -> Result<(), UnmodelledError> {
    if state
        .next_display_event()
        .is_some_and(|event| event <= tick)
    {
        return Err(missing);
    }
    Ok(())
}

/// The head that shows the driven output. lv1 prefers the second head when
/// both show it [OFW-4.93 lv1 a:0x223124-0x223180].
pub(super) fn event_head(state: &GpuState) -> Option<usize> {
    let outputs = state.display()?.outputs;
    (0..GPU_HEADS)
        .rev()
        .find(|&head| outputs[head] == GPU_DRIVEN_OUTPUT)
}

/// The guest time at which the flip that waits for the display event of `head`
/// at `event` completes. The value is `None` when no flip waits for the event,
/// or when guest time cannot reach the end of the flip's timer.
///
/// The flip completes at the event, or at the end of the first timer of either
/// head after it. When the model refuses the event, the function gives the
/// time of the event, which is the earliest time that the flip can complete.
///
/// Facts: `lv1.gpu.flips.function`, `lv1.gpu.flips.timer_end`.
pub(crate) fn waiting_flip_end(
    head: usize,
    event: GuestTicks,
    state: &GpuState,
    memory: &GuestMemory,
) -> Option<GuestTicks> {
    if state.flips().heads[head].next == GPU_FLIP_NONE {
        return None;
    }
    // The time base reaches only the changes that this function drops.
    let Ok(done) = flip::at_display_event(head, event, 0, state, memory) else {
        return Some(event);
    };
    if !done.causes.is_empty() {
        return Some(event);
    }
    let after = done.changes.iter().find_map(|change| match change {
        GpuChange::FlipsSet(flips) => Some(flips),
        _ => None,
    })?;
    let timers = after.heads.iter().filter_map(|flip| flip.timer);
    timers.filter(|&end| end > event).min()
}

/// Adds what lv1 counts in the block of each context for an event of `head`
/// at `time_base`.
///
/// Facts: `topic:lv1.gpu.display_event`.
fn count_event(
    head: usize,
    time_base: u64,
    state: &GpuState,
    memory: &GuestMemory,
    changes: &mut Vec<GpuChange>,
) -> Result<(), UnmodelledError> {
    for &slot in state.contexts().keys() {
        let count_at = GPU_HEAD_BLOCK + head * HEAD_STRIDE + GPU_HEAD_EVENTS;
        if let Some(count) = storage::block_bytes(memory, slot, count_at)? {
            changes.push(GpuChange::DisplayEventCounted {
                slot,
                head,
                count: u64::from_be_bytes(count).wrapping_add(1),
                time_base,
            });
        }
    }
    Ok(())
}

/// Whether the constructor of `context` clears the cause mask.
fn starts_masked(context: &GpuContext) -> bool {
    context.system_mode & GPU_CONTEXT_CAUSES_MASKED != 0
}

/// The real address of the doubleword whose high word is the cause mask of
/// slot `slot`.
fn cause_mask_doubleword(slot: u32) -> u64 {
    const _: () = assert!(GPU_DRIVER_INFO_CAUSE_MASK.is_multiple_of(8));
    const _: () = assert!(GPU_LV1_AREA_BASE.is_multiple_of(8));
    const _: () = assert!(GPU_DRIVER_INFO_BYTES.is_multiple_of(8));
    let block = GPU_LV1_AREA_BASE + u64::from(slot) * GPU_DRIVER_INFO_BYTES;
    block + GPU_DRIVER_INFO_CAUSE_MASK as u64
}

/// The real address of the doubleword with the cause mask of each context.
pub(crate) fn cause_mask_doublewords(state: &GpuState) -> impl Iterator<Item = u64> + '_ {
    let slots = state.contexts().keys();
    slots.map(|&slot| cause_mask_doubleword(slot))
}

/// The cause mask of `context`, which has the slot `slot`, at the time of the
/// reader. A `memory` with no driver info block gives the mask of a new
/// context.
fn cause_mask(
    slot: u32,
    context: &GpuContext,
    memory: &GuestMemory,
    masks: &MaskHistory,
) -> Result<u32, UnmodelledError> {
    let mask = storage::block_bytes(memory, slot, GPU_DRIVER_INFO_CAUSE_MASK)?;
    let new = if starts_masked(context) { 0 } else { u32::MAX };
    let stored = mask.map_or(new, u32::from_be_bytes);
    let at_time = masks.value(cause_mask_doubleword(slot), u64::from(stored) << 32);
    Ok((at_time >> 32) as u32)
}

/// The cause word of the context in slot `slot`. A `memory` with no driver
/// info block gives the word that `state` keeps.
fn cause_word(slot: u32, state: &GpuState, memory: &GuestMemory) -> Result<u32, UnmodelledError> {
    let causes = storage::block_bytes(memory, slot, GPU_DRIVER_INFO_CAUSES)?;
    let kept = state.controls().get(&slot);
    let kept = kept.map_or(0, |control| control.interrupt_causes);
    Ok(causes.map_or(kept, u32::from_be_bytes))
}

/// Raises the interrupt causes `raised` for each context, in turn, and
/// gives the irq outlets that lv1 then signals. `masks` is the history of the
/// cause masks in `memory`.
///
/// Facts: `topic:lv1.gpu.interrupt_causes`.
pub(crate) fn raise_causes(
    raised: &[u32],
    state: &GpuState,
    memory: &GuestMemory,
    masks: &MaskHistory,
    changes: &mut Vec<GpuChange>,
) -> Result<Vec<u64>, UnmodelledError> {
    let mut signalled = Vec::new();
    for (&slot, context) in state.contexts() {
        let mask = cause_mask(slot, context, memory, masks)?;
        let bits = raised.iter().fold(0, |bits, cause| bits | 1 << cause);
        let bits = if starts_masked(context) {
            bits & mask
        } else {
            bits
        };
        if bits == 0 {
            continue;
        }
        let causes = cause_word(slot, state, memory)? | bits;
        changes.push(GpuChange::InterruptCausesSet { slot, causes });
        if causes & mask != 0 {
            signalled.extend(state.context_outlets().get(&slot));
        }
    }
    Ok(signalled)
}

/// The irq outlets that lv1 signals at the end of interrupt of the outlet of
/// any context. These are the outlets of each context whose cause word and
/// cause mask have a bit in common, by slot. `masks` is the history of the
/// cause masks in `memory`.
///
/// # Errors
///
/// The function fails when a device owns a byte of one of the words.
///
/// Facts: `topic:lv1.gpu.outlet_node`.
pub(crate) fn outlets_with_a_cause(
    state: &GpuState,
    memory: &GuestMemory,
    masks: &MaskHistory,
) -> Result<Vec<u64>, UnmodelledError> {
    let mut signalled = Vec::new();
    for (&slot, context) in state.contexts() {
        let causes = cause_word(slot, state, memory)?;
        if causes & cause_mask(slot, context, memory, masks)? != 0 {
            signalled.extend(state.context_outlets().get(&slot));
        }
    }
    Ok(signalled)
}

/// Gives lv1's event on each irq outlet in `outlets` to `answer`, which
/// holds the changes before the events.
///
/// # Errors
///
/// Returns the outlet whose event the model does not cover, with the case.
pub(crate) fn signal(
    outlets: &[u64],
    origin: RaiseOrigin,
    interrupt: &InterruptGroupState,
    memory: &GuestMemory,
    answer: &mut HypercallAnswer,
) -> Result<(), (u64, UnmodelledError)> {
    for &id in outlets {
        // An earlier outlet can share the plug's doubleword. A thread that
        // an earlier outlet woke tests its shadow only after all of them.
        let after = interrupt.after(&answer.changes);
        let state = RaiseState {
            bitmaps: after.bitmaps(),
            ports: after.ports(),
            paused: interrupt.paused(),
            storage: memory,
        };
        raise::event(origin, &state, id, answer).map_err(|error| (id, error))?;
    }
    let mut woken = BTreeSet::new();
    answer.changes.retain(|change| match change {
        StateChange::Interrupt(change) => match **change {
            InterruptChange::ThreadWoken(thread) => woken.insert(thread),
            _ => true,
        },
        _ => true,
    });
    Ok(())
}

/// What lv1 does for the event that is due at the tick of `event`: the end
/// of a flip timer, or else the display event. For a display event, one of
/// the changes sets the time of the next one, or stops the events.
///
/// Facts: `lv1.gpu.display_event.order`, `topic:lv1.gpu.flips`.
fn due_work(
    event: &DisplayEvent,
    state: &GpuState,
    memory: &GuestMemory,
) -> Result<Done, UnmodelledError> {
    let time_base = PPU_TIME_BASE_ORIGIN
        .wrapping_add(ticks_to_tb(event.tick.raw()))
        .max(event.time_base);
    let timer = state.flips().next_timer();
    if timer.is_some_and(|end| end <= event.tick) {
        return flip::at_timer_end(event.tick, time_base, state, memory);
    }
    let head = event_head(state);
    let source = after_event(head, event.tick, state);
    let Some(head) = head else {
        return Ok(Done {
            changes: source,
            causes: Vec::new(),
        });
    };
    let mut done = flip::at_display_event(head, event.tick, time_base, state, memory)?;
    done.changes.extend(source);
    count_event(head, time_base, state, memory, &mut done.changes)?;
    // The cause of a display event is the number of its head.
    done.causes.push(head as u32);
    Ok(done)
}

/// What the display event `event` or the end of a flip timer does, with the
/// group changes that the hypervisor applies.
///
/// # Errors
///
/// Returns [`HypercallRefusal::DisplayEvent`] in these cases:
/// - a device owns a byte of a driver info block that lv1 reads;
/// - the event sets a flip timer whose length no source gives;
/// - lv1's event on an outlet, or the return of a woken or signalled thread,
///   is a case that the model does not cover;
/// - a register file of `memory` cannot settle the event's writes.
///
/// Facts: `topic:lv1.gpu.display_event`.
pub(crate) fn display_entry(
    event: &DisplayEvent,
    firmware: Option<&str>,
    groups: &GroupStates,
    memory: &GuestMemory,
    msrs: &SavedMsrs,
    running: &RunningThreads,
) -> Result<(DeviceInterruptAnswer, Vec<StateChange>), HypercallRefusal> {
    let refusal = |outlet| {
        move |error: UnmodelledError| HypercallRefusal::DisplayEvent {
            outlet,
            what: error.what,
        }
    };
    let state = groups.gpu();
    let done = due_work(event, state, memory).map_err(refusal(0))?;
    let mut changes = done.changes;
    let masks = groups.interrupt().bitmaps().mask_history();
    let signalled = raise_causes(&done.causes, state, memory, masks, &mut changes);
    let signalled = signalled.map_err(refusal(0))?;
    let changes: Vec<StateChange> = changes.into_iter().map(StateChange::from).collect();
    let origin = RaiseOrigin {
        caller: Caller::Device,
        unit: event.unit,
        tick: event.tick,
    };
    // The r3 and the return path of this answer reach no thread.
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.effects = storage::change_writes(&changes, event.unit, event.tick, memory);
    answer.changes = changes;
    signal(&signalled, origin, groups.interrupt(), memory, &mut answer)
        .map_err(|(outlet, error)| refusal(outlet)(error))?;
    let outlet = signalled.last().copied().unwrap_or(0);
    with_returns(answer, firmware, groups, memory, msrs, running).map_err(refusal(outlet))
}

/// `answer`, which no thread asked for, with the return of each thread that
/// it wakes or signals. The second value holds the group changes that the
/// hypervisor applies.
///
/// # Errors
///
/// The function fails in these cases:
/// - the return of a woken or signalled thread is a case that the model does
///   not cover;
/// - a register file of `memory` cannot settle the writes.
pub(super) fn with_returns(
    answer: HypercallAnswer,
    firmware: Option<&str>,
    groups: &GroupStates,
    memory: &GuestMemory,
    msrs: &SavedMsrs,
    running: &RunningThreads,
) -> Result<(DeviceInterruptAnswer, Vec<StateChange>), UnmodelledError> {
    let ppe_id = firmware.and_then(game_os_logical_ppe_id);
    let (resumed, interrupted) =
        wake_returns(ppe_id, groups, memory, msrs, running, &answer.changes)?;
    if !storage::settles(memory, &answer.effects) {
        return Err(UnmodelledError::new(
            "a memory write that a device register file cannot settle",
        ));
    }
    let done = DeviceInterruptAnswer {
        effects: answer.effects,
        resumed,
        interrupted,
    };
    Ok((done, answer.changes))
}

#[cfg(test)]
#[path = "tests/display_event_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/end_of_interrupt_tests.rs"]
mod end_of_interrupt_tests;

#[cfg(test)]
#[path = "tests/display_event_tests.rs"]
pub(super) mod tests;
