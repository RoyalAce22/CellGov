//! Routes a device request line to its irq outlet: the outlet that hypercall
//! 120 bound to it, or for the audio device an outlet of the GPU open.
//!
//! A device event has no caller, so a running thread on the outlet's plug gets
//! an interprocessor interrupt. See [`crate::group::interrupt::raise::event`]
//! and [`crate::interprocessor`].
//!
//! No image read gives the source that a device interrupt has at the IIC, or
//! the hardware thread that the IIC sends it to. So CellGov runs lv1's event
//! on the bound outlet directly.
//!
//! The audio device interrupts through the GPU, so its event runs on the first
//! outlet of the GPU open. lv1 masks the audio interrupt from that event to the
//! end of interrupt of the outlet. The outlet's pending byte is set for the
//! same time, so CellGov does not keep the mask.
//!
//! Facts: `topic:lv1.dispatch.device_interrupt`, `topic:lv1.interrupt.a_device_interrupt_s_node`,
//! `topic:hw.audio_output.interrupt`, `topic:lv1.gpu.outlet_node`.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestMemory, Line};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_time::GuestTicks;

use crate::answer::{unmodelled, HypercallAnswer, HypercallRefusal, ThreadInterrupt, ThreadResume};
use crate::device_line::GPU_AUDIO_INTERRUPT;
use crate::external::wake_returns;
use crate::group::gpu::audio_outlet;
use crate::group::interrupt::raise::{self, Caller, RaiseOrigin, RaiseState};
use crate::group::state::{GroupStates, StateChange};
use crate::interprocessor::RunningThreads;
use crate::return_path::SavedMsrs;

/// The request line of one device interrupt, as the runtime samples it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceInterrupt {
    /// The device interrupt id, as hypercall 120 takes it in r3, or
    /// [`GPU_AUDIO_INTERRUPT`].
    pub interrupt: u64,
    /// The level of the device's request line.
    pub line: Line,
    /// The unit that the event's memory writes carry.
    pub unit: UnitId,
    /// The guest time that the event's memory writes carry.
    pub tick: GuestTicks,
}

/// What the event of a device interrupt does, for the runtime to apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInterruptAnswer {
    /// The memory writes, at real addresses: the status shadow
    /// doubleword in the plug thread's bitmap.
    pub effects: Vec<Effect>,
    /// Each paused thread that the event woke, which returns from its
    /// `pause`.
    pub resumed: Vec<ThreadResume>,
    /// Each running thread that the event sent an interprocessor
    /// interrupt.
    pub interrupted: Vec<ThreadInterrupt>,
}

/// The event of `device`, with the group changes that the hypervisor
/// applies, or `None` when the event changes nothing.
///
/// The answer is `None` in these cases:
/// - no outlet is bound to the interrupt id, so nothing reaches a thread,
///   whatever the line. The GPU open binds the outlet of
///   [`GPU_AUDIO_INTERRUPT`];
/// - the outlet's pending byte is set, so lv1's event returns at once,
///   whatever the line;
/// - the line is low.
///
/// # Errors
///
/// Returns [`HypercallRefusal::DeviceInterrupt`] in these cases:
/// - the line is unknown, and the bound outlet's pending byte is clear;
/// - lv1's event or the return of a woken or signalled thread is a case
///   that the model does not cover;
/// - a register file of `storage` cannot settle the event's writes.
pub(crate) fn device_entry(
    device: &DeviceInterrupt,
    firmware: Option<&str>,
    groups: &GroupStates,
    storage: &GuestMemory,
    msrs: &SavedMsrs,
    running: &RunningThreads,
) -> Result<Option<(DeviceInterruptAnswer, Vec<StateChange>)>, HypercallRefusal> {
    let refusal = |what| HypercallRefusal::DeviceInterrupt {
        interrupt: device.interrupt,
        what,
    };
    let interrupt = groups.interrupt();
    let outlet = match device.interrupt {
        GPU_AUDIO_INTERRUPT => audio_outlet(groups.gpu()),
        id => interrupt.bindings().outlet(id),
    };
    let Some(outlet) = outlet else {
        return Ok(None);
    };
    if interrupt.ports().is_pending(outlet) {
        return Ok(None);
    }
    match device.line {
        Line::Low => return Ok(None),
        Line::Unknown => {
            return Err(refusal(unmodelled(
                "an unknown request line of a device interrupt whose irq outlet is bound",
            )))
        }
        Line::High => {}
    }
    let state = RaiseState {
        bitmaps: interrupt.bitmaps(),
        ports: interrupt.ports(),
        paused: interrupt.paused(),
        storage,
    };
    let origin = RaiseOrigin {
        caller: Caller::Device,
        unit: device.unit,
        tick: device.tick,
    };
    // The event adds its writes and changes to an answer; the r3 and the
    // return path of this answer reach no thread.
    let mut event = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    raise::event(origin, &state, outlet, &mut event).map_err(|error| refusal(error.what))?;
    let ppe_id = firmware.and_then(game_os_logical_ppe_id);
    let (resumed, interrupted) =
        wake_returns(ppe_id, groups, storage, msrs, running, &event.changes)
            .map_err(|error| refusal(error.what))?;
    let writes: Vec<ByteRange> = event
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::SharedWriteIntent { range, .. } => Some(*range),
            _ => None,
        })
        .collect();
    if storage.unsettled_by(&writes, &[]).is_some() {
        return Err(refusal(unmodelled(
            "a memory write that a device register file cannot settle",
        )));
    }
    let answer = DeviceInterruptAnswer {
        effects: event.effects,
        resumed,
        interrupted,
    };
    Ok(Some((answer, event.changes)))
}

#[cfg(test)]
#[path = "tests/device_interrupt_fixture.rs"]
pub(crate) mod fixture;

#[cfg(test)]
#[path = "tests/device_interrupt_tests.rs"]
mod tests;
