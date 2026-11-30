//! The event of a device interrupt on the irq outlet that hypercall 120
//! bound to it. No hypercall gives this event.
//!
//! A device interrupt reaches lv1 through the IIC of a PPE thread. lv1's
//! external interrupt handler drains the thread's interrupt pending port
//! [OFW-4.93 lv1 a:0x2C2E84-0x2C2EBC]. For each entry, it takes bits 52
//! to 55 [OFW-4.93 lv1 a:0x2C2F18], the low four bits of the interrupt
//! source field, which names the unit that sent the interrupt
//! [CBEA p:260 s:21.3]. It then calls the function that a table of the
//! IIC object gives for that source [OFW-4.93 lv1 a:0x2C2F24-0x2C2F50].
//!
//! lv1's poll of the device interrupt controller gives a bound outlet
//! its event [OFW-4.93 lv1 a:0x2C0CBC-0x2C0CF4]; see
//! [`cellgov_ps3_abi::lv1::end_of_interrupt`]. lv1's setup registers the
//! poll, with the system's device interrupt table, as the function for
//! source 11 in an interrupt object of each of the two hardware threads
//! [OFW-4.93 lv1 a:0x3155AC-0x315620]. The registration writes the entry
//! layout that the call above reads [OFW-4.93 lv1 a:0x3AE968-0x3AE98C].
//! No image read gives these facts:
//! - the source that a device interrupt has at the IIC, and so which
//!   function the table gives for it;
//! - which hardware thread the IIC sends a device interrupt to.
//!
//! So CellGov runs lv1's event on the bound outlet, as a hypercall's
//! event runs it; see [`crate::group::interrupt::raise::event`]. The
//! event has no caller, so a running thread of the outlet's plug gets an
//! interprocessor interrupt; see [`crate::interprocessor`].

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestMemory, Line};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_time::GuestTicks;

use crate::answer::{HypercallAnswer, HypercallRefusal, ThreadInterrupt, ThreadResume};
use crate::external::wake_returns;
use crate::group::interrupt::raise::{self, Caller, RaiseOrigin, RaiseState};
use crate::group::state::{GroupStates, StateChange};
use crate::interprocessor::RunningThreads;
use crate::return_path::SavedMsrs;

/// The request line of one device interrupt, as the runtime samples it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceInterrupt {
    /// The device interrupt id, as hypercall 120 takes it in r3.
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
///   whatever the line;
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
    let refusal = |what: &'static str| HypercallRefusal::DeviceInterrupt {
        interrupt: device.interrupt,
        what,
    };
    let interrupt = groups.interrupt();
    let Some(outlet) = interrupt.bindings().outlet(device.interrupt) else {
        return Ok(None);
    };
    if interrupt.ports().is_pending(outlet) {
        return Ok(None);
    }
    match device.line {
        Line::Low => return Ok(None),
        Line::Unknown => {
            return Err(refusal(
                "an unknown request line of a device interrupt whose irq outlet is bound",
            ))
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
        return Err(refusal(
            "a memory write that a device register file cannot settle",
        ));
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
