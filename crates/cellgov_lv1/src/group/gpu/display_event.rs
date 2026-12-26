//! lv1's interrupt handler for a display head: the display event that comes
//! once in each period of the video mode.
//!
//! The first context starts the clock, and the first event comes one period
//! after that call. No source gives the phase of the console's display, so
//! this phase is a choice of CellGov. The free of the last context stops the
//! clock, because an event then changes nothing.
//!
//! Facts: `topic:lv1.gpu.display_event`, `topic:lv1.gpu.interrupt_causes`.

use std::collections::BTreeSet;

use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::ppu::PPU_TIME_BASE_ORIGIN;
use cellgov_ps3_abi::lv1::gpu::{
    GPU_CONTEXT_CAUSES_MASKED, GPU_DISPLAY_PERIOD_TIME_BASE, GPU_DRIVEN_OUTPUT,
    GPU_DRIVER_INFO_CAUSES, GPU_DRIVER_INFO_CAUSE_MASK, GPU_HEADS, GPU_HEAD_BLOCK, GPU_HEAD_EVENTS,
};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv2::rsx::driver_info::{DRIVER_QUEUE_PENDING, HEAD_STRIDE};
use cellgov_time::{tb_to_ticks, ticks_to_tb, GuestTicks};

use super::{storage, GpuChange, GpuState};
use crate::answer::{HypercallAnswer, HypercallRefusal, UnmodelledError};
use crate::device_interrupt::DeviceInterruptAnswer;
use crate::external::wake_returns;
use crate::group::interrupt::raise::{self, Caller, RaiseOrigin, RaiseState};
use crate::group::interrupt::InterruptChange;
use crate::group::state::{GroupStates, StateChange};
use crate::interprocessor::RunningThreads;
use crate::return_path::SavedMsrs;

/// The guest time from one display event to the next.
const PERIOD: GuestTicks = GuestTicks::new(tb_to_ticks(GPU_DISPLAY_PERIOD_TIME_BASE, 1));

/// The display event that is due, as the runtime gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayEvent {
    /// The unit that the event's memory writes carry.
    pub unit: UnitId,
    /// The guest time of the event.
    pub tick: GuestTicks,
    /// The highest time base that any unit read before the event.
    pub time_base: u64,
}

/// The change that starts the display clock for a context that a call makes
/// at `tick`, or `None` when the clock runs.
pub(super) fn start(state: &GpuState, tick: GuestTicks) -> Option<GpuChange> {
    state
        .next_display_event()
        .is_none()
        .then(|| GpuChange::DisplayEventDue(tick.checked_add(PERIOD)))
}

/// The head that shows the driven output. lv1 prefers the second head when
/// both show it [OFW-4.93 lv1 a:0x223124-0x223180].
fn event_head(state: &GpuState) -> Option<usize> {
    let outputs = state.display()?.outputs;
    (0..GPU_HEADS)
        .rev()
        .find(|&head| outputs[head] == GPU_DRIVEN_OUTPUT)
}

/// Adds what lv1 writes in the block of each context for an event of
/// `head`.
///
/// Facts: `topic:lv1.gpu.display_event`.
fn count_event(
    event: &DisplayEvent,
    head: usize,
    state: &GpuState,
    memory: &GuestMemory,
    changes: &mut Vec<StateChange>,
) -> Result<(), UnmodelledError> {
    let time_base = PPU_TIME_BASE_ORIGIN
        .wrapping_add(ticks_to_tb(event.tick.raw()))
        .max(event.time_base);
    for (&slot, control) in state.controls() {
        let kept = control.flip_status[head];
        let word = storage::flip_status_word(memory, slot, head)?.unwrap_or(kept);
        let word = word & !DRIVER_QUEUE_PENDING;
        let index = head;
        changes.push(GpuChange::FlipStatusSet { slot, index, word }.into());
        let count_at = GPU_HEAD_BLOCK + head * HEAD_STRIDE + GPU_HEAD_EVENTS;
        if let Some(count) = storage::block_bytes(memory, slot, count_at)? {
            let counted = GpuChange::DisplayEventCounted {
                slot,
                head,
                count: u64::from_be_bytes(count).wrapping_add(1),
                time_base,
            };
            changes.push(counted.into());
        }
    }
    Ok(())
}

/// Raises the interrupt cause `cause` for each context, and gives the irq
/// outlets that lv1 then signals.
///
/// Facts: `topic:lv1.gpu.interrupt_causes`.
fn raise_cause(
    cause: u32,
    state: &GpuState,
    memory: &GuestMemory,
    changes: &mut Vec<StateChange>,
) -> Result<Vec<u64>, UnmodelledError> {
    let mut signalled = Vec::new();
    for (&slot, context) in state.contexts() {
        let word = |offset| {
            storage::block_bytes(memory, slot, offset).map(|word| word.map(u32::from_be_bytes))
        };
        let starts_masked = context.system_mode & GPU_CONTEXT_CAUSES_MASKED != 0;
        let mask = word(GPU_DRIVER_INFO_CAUSE_MASK)?;
        let mask = mask.unwrap_or(if starts_masked { 0 } else { u32::MAX });
        let bit = 1 << cause;
        if starts_masked && mask & bit == 0 {
            continue;
        }
        let kept = state
            .controls()
            .get(&slot)
            .map_or(0, |control| control.interrupt_causes);
        let causes = word(GPU_DRIVER_INFO_CAUSES)?.unwrap_or(kept) | bit;
        changes.push(GpuChange::InterruptCausesSet { slot, causes }.into());
        if causes & mask != 0 {
            signalled.extend(state.context_outlets().get(&slot));
        }
    }
    Ok(signalled)
}

/// What the display event `event` does, with the group changes that the
/// hypervisor applies. One of the changes sets the time of the next event.
///
/// # Errors
///
/// Returns [`HypercallRefusal::DisplayEvent`] in these cases:
/// - a device owns a byte of a driver info block that lv1 reads;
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
    let mut changes = vec![GpuChange::DisplayEventDue(event.tick.checked_add(PERIOD)).into()];
    let mut signalled = Vec::new();
    if let Some(head) = event_head(state) {
        count_event(event, head, state, memory, &mut changes).map_err(refusal(0))?;
        // The cause of a display event is the number of its head.
        signalled = raise_cause(head as u32, state, memory, &mut changes).map_err(refusal(0))?;
    }
    let origin = RaiseOrigin {
        caller: Caller::Device,
        unit: event.unit,
        tick: event.tick,
    };
    // The r3 and the return path of this answer reach no thread.
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.effects = storage::change_writes(&changes, event.unit, event.tick, memory);
    answer.changes = changes;
    let mut outlet = 0;
    for id in signalled {
        outlet = id;
        // An earlier outlet can share the plug's doubleword. A thread that
        // an earlier outlet woke tests its shadow only after all of them.
        let after = groups.interrupt().after(&answer.changes);
        let state = RaiseState {
            bitmaps: after.bitmaps(),
            ports: after.ports(),
            paused: groups.interrupt().paused(),
            storage: memory,
        };
        raise::event(origin, &state, id, &mut answer).map_err(refusal(id))?;
    }
    let mut woken = BTreeSet::new();
    answer.changes.retain(|change| match change {
        StateChange::Interrupt(change) => match **change {
            InterruptChange::ThreadWoken(thread) => woken.insert(thread),
            _ => true,
        },
        _ => true,
    });
    let ppe_id = firmware.and_then(game_os_logical_ppe_id);
    let (resumed, interrupted) =
        wake_returns(ppe_id, groups, memory, msrs, running, &answer.changes)
            .map_err(refusal(outlet))?;
    if !storage::settles(memory, &answer.effects) {
        const UNSETTLED: UnmodelledError =
            UnmodelledError::new("a memory write that a device register file cannot settle");
        return Err(refusal(outlet)(UNSETTLED));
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
#[path = "tests/display_event_tests.rs"]
mod tests;
