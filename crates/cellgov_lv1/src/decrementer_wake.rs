//! Resumes a thread at its decrementer deadline after an lv1 pause in mode 0.
//! The wake completes the original pause with r3 = 0.
//! [`ThreadResume`] clears DEC on resume even if DEC was already negative.
//!
//! Facts: `topic:lv1.dispatch.decrementer_wake`.

use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::PAUSE;

use crate::answer::{unmodelled, HypercallRefusal, ThreadResume, UnmodelledError};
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
    /// Whether nothing but decrementers and the display clock can still
    /// wake a thread: no unit runs, and no other event is pending. The value
    /// does not cover an interrupt that a paused thread's status shadow holds.
    pub nothing_else_left: bool,
}

/// The reason of the stop at a request whose SPE waits for a block while
/// each thread waits.
///
/// The SPE's own events are events of the run, so
/// [`DecrementerWake::nothing_else_left`] is clear while one is due.
///
/// The stop does not prove that no thread can give the block. A kernel that
/// queues it after a later decrementer interrupt stops here too, when no SPE
/// that runs a request has a run time limit.
const UNANSWERED_REQUEST: &str = "the end of the request that `authenticate_program_segment` \
                                  started on a type 1 SPE, which waits for a block while each \
                                  thread waits";

/// The [`ThreadResume`] of the thread of `wake`, or `None` when lv1
/// holds that thread in no pause that its decrementer ends.
///
/// # Errors
///
/// Returns [`HypercallRefusal::UnmodelledInput`] for the `pause` of the
/// thread in these cases:
/// - the test of its return refuses; see [`wake_return`];
/// - a type 1 SPE runs a request, [`DecrementerWake::nothing_else_left`] is
///   set, no such SPE has a run time limit, and no paused thread takes an
///   interrupt at its own decrementer wake. The kernel's idle thread pauses
///   in mode 0 in a loop, so its decrementer would wake it without end while
///   the SPE waits for a block. The test of the return of the other paused
///   thread can refuse here too.
///
/// With a run time limit, the wakes go on, because the kernel can queue the
/// block at a later decrementer interrupt. At the limit,
/// [`crate::Hypervisor::find_segment_commands`] refuses the request, and the
/// run stops.
///
/// Facts: `lv1.interrupt.4_93_kernel_s_call_of_pause.1`.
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
    let refusal = |what| HypercallRefusal::UnmodelledInput {
        number: PAUSE,
        unit: wake.unit,
        pc: wake.pc,
        what,
    };
    let spe = groups.spe();
    let waits_without_end = !spe.enabled().requests().requests().is_empty()
        && !(spe.segments().loads().values()).any(|load| load.run_limit().is_some());
    if wake.nothing_else_left && waits_without_end {
        let interrupt_left = a_wake_raises_an_interrupt(firmware, groups, storage, msrs)
            .map_err(|error| refusal(error.what))?;
        if !interrupt_left {
            return Err(refusal(unmodelled(UNANSWERED_REQUEST)));
        }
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
        .map_err(|error| refusal(error.what))
}

/// Whether a paused thread takes an external interrupt when its decrementer
/// ends the pause.
///
/// A raise of a masked plug leaves its bit in the status shadow and wakes no
/// thread. When a later store sets the bit in the mask, only the test of the
/// thread's next return finds the bit.
///
/// Facts: `lv1.interrupt.test_of_the_shadow_against_the_mask.1`.
fn a_wake_raises_an_interrupt(
    firmware: Option<&str>,
    groups: &GroupStates,
    storage: &GuestMemory,
    msrs: &SavedMsrs,
) -> Result<bool, UnmodelledError> {
    for paused in groups.interrupt().paused().threads() {
        if !paused.decrementer_wakes {
            continue;
        }
        let resume = wake_return(paused.thread, firmware, groups, storage, msrs)?;
        if resume.external.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
#[path = "tests/decrementer_wake_tests.rs"]
mod tests;
