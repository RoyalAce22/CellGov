//! The decrementer wake of a thread that lv1 paused in mode 0.
//!
//! lv1's timer ends the pause at the thread's deadline, the time base
//! plus the decrementer. When the timer fires, lv1 sets the byte at
//! +1830, the pending decrementer interrupt. The `pause` handler returns
//! r3 = 0 whatever ended the pause, so the answer that the call gave
//! when the thread paused is the answer of the wake.
//!
//! The [`ThreadResume`] of the wake sets
//! [`ThreadResume::clears_decrementer`], so the thread reads DEC = 0 at
//! its resume. This holds also after a pause whose decrementer was
//! already negative.
//!
//! Facts: `docs/reference/facts/lv1/dispatch.md`, section `The decrementer wake`.

use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::PAUSE;

use crate::answer::{HypercallRefusal, ThreadResume};
use crate::external::wake_return;
use crate::group::state::GroupStates;
use crate::return_path::SavedMsrs;

/// The decrementer wake of one paused thread, as the runtime asks for it
/// at the thread's deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecrementerWake {
    /// The unit that runs the thread.
    pub unit: UnitId,
    /// The PPE hardware thread.
    pub thread: u8,
    /// The address of the `sc` of the thread's `pause`.
    pub pc: u64,
}

/// The [`ThreadResume`] of the thread of `wake`, or `None` when lv1
/// holds that thread in no pause that its decrementer ends.
///
/// # Errors
///
/// Returns [`HypercallRefusal::UnmodelledInput`] for the `pause` of the
/// thread when the test of its return refuses; see [`wake_return`].
pub(crate) fn wake_entry(
    wake: &DecrementerWake,
    firmware: Option<&str>,
    groups: &GroupStates,
    storage: &GuestMemory,
    msrs: &SavedMsrs,
) -> Result<Option<ThreadResume>, HypercallRefusal> {
    let paused = groups.interrupt().paused().thread(wake.thread);
    if !paused.is_some_and(|p| p.decrementer_wakes) {
        return Ok(None);
    }
    // lv1's timer sets the byte at +1830 as it ends the pause
    // [OFW-4.93 lv1 a:0x2C5D2C].
    wake_return(wake.thread, firmware, groups, storage, msrs)
        .map(|resume| {
            Some(ThreadResume {
                clears_decrementer: true,
                ..resume
            })
        })
        .map_err(|error| HypercallRefusal::UnmodelledInput {
            number: PAUSE,
            unit: wake.unit,
            pc: wake.pc,
            what: error.what,
        })
}

#[cfg(test)]
#[path = "tests/decrementer_wake_tests.rs"]
mod tests;
