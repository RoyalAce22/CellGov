//! Hypercall 9, `pause`: lv1 pauses the calling thread until an
//! interrupt wakes it. The hypervisor keeps each paused thread, its
//! decrementer wake flag and the time base at which its decrementer
//! becomes negative.
//!
//! lv1 pauses the thread that makes the call; see
//! [`cellgov_ps3_abi::lv1::pause`]. So the handler reads
//! [`HypercallRequest::thread`].
//!
//! A raise on an unmasked plug of a paused thread wakes it; see
//! [`super::raise::raise`]. The wake ends the pause, and the thread
//! returns from the call through lv1's vector, which checks the thread's
//! status shadow against its mask; see
//! [`cellgov_ps3_abi::lv1::interrupt_mask`]. In mode 0, the thread's
//! decrementer also wakes it; see [`crate::DecrementerWake`].

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::PAUSE;
use cellgov_ps3_abi::lv1::pause::{
    pause_handler, PAUSE_MODE_DECREMENTER_IGNORED, PAUSE_MODE_DECREMENTER_WAKES, PAUSE_MODE_R3,
};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::bitmap::{IrqStateBitmapKey, IrqStateBitmapState};
use super::raise::unmasked;
use super::{InterruptChange, PAUSED_THREAD_SOURCE};
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::interprocessor::{clears_decrementer, RunningThread};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: PAUSE,
    name: "pause",
    cost: None,
    handler: |request, input| {
        pause(
            request,
            input.firmware,
            input.groups.interrupt().bitmaps(),
            input.storage,
            input.registers,
        )
    },
}];

/// One thread that lv1 paused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PausedThread {
    /// The PPE hardware thread that made the call.
    pub thread: u8,
    /// Whether a decrementer interrupt wakes the thread: lv1's wake flag,
    /// set for mode 0.
    pub decrementer_wakes: bool,
    /// The first time base of the pause at which the thread's decrementer
    /// is negative, or `None` for a unit that gives no registers.
    pub decrementer_expiry: Option<u64>,
}

impl PausedThread {
    /// Whether lv1 took the thread's decrementer interrupt by the time base
    /// `time_base`.
    ///
    /// lv1 takes it when the decrementer becomes negative, and records the
    /// interrupt in the byte at +1830 of the thread's context until the
    /// thread returns. The 32-bit decrementer reads positive again 2^31
    /// time base ticks later, so a read at the wake does not show the
    /// interrupt.
    ///
    /// Facts: `lv1.interrupt.pause_step.3`, `lv1.interrupt.pause_step.wait_loop_window`,
    /// `lv1.dispatch.interprocessor_interrupt.decrementer_vector_target`,
    /// `lv1.dispatch.hrfid_return.decrementer_byte`.
    pub(crate) fn decrementer_expired(&self, time_base: u64) -> bool {
        self.decrementer_expiry
            .is_some_and(|expiry| expiry <= time_base)
    }
}

/// Fields 1 and 2: the thread and the wake flag. Fields 3 and 4, for a
/// thread with an expiry: 1, and the expiry.
impl LaneValue for PausedThread {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.thread));
        lanes.lane(2, 0, u64::from(self.decrementer_wakes));
        if let Some(expiry) = self.decrementer_expiry {
            lanes.lane(3, 0, 1);
            lanes.lane(4, 0, expiry);
        }
    }
}

/// The threads that lv1 paused, by thread.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PausedThreadState {
    paused: BTreeMap<u8, PausedThread>,
}

impl PausedThreadState {
    /// Each paused thread, in thread order.
    pub fn threads(&self) -> impl Iterator<Item = PausedThread> + '_ {
        self.paused.values().copied()
    }

    /// The paused thread `thread`, or `None` when that thread is not
    /// paused.
    pub fn thread(&self, thread: u8) -> Option<PausedThread> {
        self.paused.get(&thread).copied()
    }

    /// Keeps `paused`.
    pub(crate) fn pause(&mut self, paused: PausedThread) {
        self.paused.insert(paused.thread, paused);
    }

    /// Ends the pause of the thread `thread`, as lv1's wake clears the
    /// thread's pause flag.
    pub(crate) fn wake(&mut self, thread: u8) {
        self.paused.remove(&thread);
    }

    /// The sync-state terms of the paused threads.
    ///
    /// Each paused thread is one object of the lane source
    /// `PAUSED_THREAD_SOURCE`, keyed by its index in thread order. A
    /// state with no paused thread adds no term.
    pub fn sync_term(&self) -> u128 {
        (0u64..)
            .zip(self.threads())
            .fold(0u128, |sum, (index, paused)| {
                sum.wrapping_add(lanes::value_term(PAUSED_THREAD_SOURCE, index, &paused))
            })
    }
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what: unmodelled(what),
    })
}

/// Hypercall 9: pauses the calling thread in the mode r3.
///
/// For mode 0 or 1, the answer is r3 = 0 with r4 to r10 cleared. lv1
/// ends the call with no pause in these cases:
/// - the caller's status shadow holds a bit that its mask holds
///   [OFW-4.93 lv1 a:0x2C6930-0x2C695C];
/// - in mode 0, the caller's decrementer is negative. lv1's handler then
///   takes the decrementer interrupt before the pause step, and the step
///   finds the byte at +1830 set. The return writes DEC = 0; see
///   [`HypercallAnswer::clears_decrementer`].
///
/// Otherwise the caller pauses: the answer carries the paused thread, and
/// the hypervisor keeps it. `registers` gives the caller's decrementer.
///
/// Any other mode gets [`PAUSE_MODE_R3`] with r4 to r10 cleared, and the
/// caller does not pause.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the request names no hardware thread;
/// - the test of the shadow against the mask is a refusal of
///   [`unmasked`].
///
/// Facts: `lv1.interrupt.pause_step.handler_window`, `lv1.interrupt.pause_step.2`,
/// `lv1.interrupt.pause_step.3`.
pub(crate) fn pause(
    request: &HypercallRequest,
    firmware: Option<&str>,
    bitmaps: &IrqStateBitmapState,
    storage: &GuestMemory,
    registers: Option<RunningThread>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| pause_handler(fw).is_some()) else {
        return refuse(
            request,
            "a pause at a firmware whose lv1 handler is not read",
        );
    };
    let decrementer_wakes = match request.r(3) {
        PAUSE_MODE_DECREMENTER_WAKES => true,
        PAUSE_MODE_DECREMENTER_IGNORED => false,
        _ => return HypercallDisposition::Answered(HypercallAnswer::lv1_status(PAUSE_MODE_R3, [])),
    };
    let Some(thread) = request.thread else {
        return refuse(request, "a pause from a unit that names no hardware thread");
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    let expired = registers.is_some_and(|r| clears_decrementer(r.decrementer));
    if decrementer_wakes && expired {
        return HypercallDisposition::Answered(answer);
    }
    let pending = match game_os_logical_ppe_id(firmware) {
        Some(ppe_id) => unmasked(bitmaps, IrqStateBitmapKey { ppe_id, thread }, storage),
        None => Ok(false),
    };
    match pending {
        Ok(true) => return HypercallDisposition::Answered(answer),
        Ok(false) => {}
        Err(error) => return error.refusal(request),
    }
    answer.push_change(InterruptChange::ThreadPaused(PausedThread {
        thread,
        decrementer_wakes,
        decrementer_expiry: registers.map(|registers| registers.decrementer_expiry()),
    }));
    answer.pauses_caller = true;
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/pause_tests.rs"]
mod tests;
