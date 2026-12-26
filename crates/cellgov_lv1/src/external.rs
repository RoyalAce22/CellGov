//! The external interrupt of each return from lv1 that a call causes.
//!
//! A call returns to its caller, unless it pauses the caller. A call that
//! wakes a paused thread also makes that thread return from its `pause`.
//! Each return ANDs the thread's status shadow with its mask, and raises
//! the thread's external interrupt for a nonzero result; see
//! [`cellgov_ps3_abi::lv1::interrupt_mask`].
//!
//! A call that sends a running thread an interprocessor interrupt makes
//! that thread enter lv1's handler, which makes the same test; see
//! [`crate::interprocessor`].

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::table::opens_interrupts;

use crate::answer::{
    HypercallAnswer, HypercallDisposition, ReturnPath, ThreadInterrupt, ThreadResume,
    UnmodelledError,
};
use crate::group::interrupt::bitmap::IrqStateBitmapKey;
use crate::group::interrupt::pause::PausedThreadState;
use crate::group::interrupt::raise::unmasked;
use crate::group::interrupt::{InterruptChange, InterruptGroupState};
use crate::group::state::{GroupStates, StateChange};
use crate::interprocessor::{clears_decrementer, handler_raise, RunningThreads};
use crate::request::HypercallRequest;
use crate::return_path::{external_raise, ExternalRaise, SavedMsrs};

/// `answer` with the external interrupt of each return that it causes,
/// or the refusal of `request` when CellGov does not model one of them.
///
/// The test reads the interrupt state that `groups` holds after the
/// answer's changes, and the mask doublewords in `storage`. It covers
/// these returns:
/// - the caller's return, for an answer through `hrfid` that does not
///   pause the caller [OFW-4.93 lv1 a:0x0FC4-0x101C];
/// - the return of each thread that the answer wakes. The thread returns
///   from `pause` through the same vector.
///
/// It also gives the external interrupt of lv1's handler for each running
/// thread that the answer signals. The handler reads the registers that
/// `running` gives; see [`handler_raise`].
///
/// The caller's return writes DEC = 0 when lv1 takes the caller's
/// decrementer interrupt in the handler. That happens when the call sets
/// `MSR[EE]` ([`opens_interrupts`]) and the caller's decrementer in
/// `running` is negative. The caller keeps its decrementer in these cases:
/// - it has no slot in `running`;
/// - no capture gives the hypercall table of `firmware`. CellGov then does
///   not know whether the call sets `MSR[EE]`.
///
/// CellGov chose to test the decrementer once, at the time of the call,
/// because it charges no time for the handler. On the console, lv1 also
/// takes a decrementer interrupt that comes while the handler runs with
/// `MSR[EE]` set. No capture gives the length of that time.
///
/// The `rfid` return for a number past the table makes no test
/// [OFW-4.93 lv1 a:0x0C44-0x0C58]. A firmware whose logical PPE id no
/// table gives makes no test either.
///
/// The disposition is a refusal in these cases:
/// - the shadow test refuses; see [`unmasked`];
/// - a return raises the interrupt, and `msrs` gives no saved MSR for its
///   thread;
/// - a return raises the interrupt, and [`external_raise`] refuses;
/// - [`handler_raise`] refuses for a signalled thread;
/// - the answer signals a thread, and the call makes no test.
///
/// Facts: `lv1.interrupt.pause_step.3`, `lv1.dispatch.hrfid_return.decrementer_byte`,
/// `lv1.dispatch.interprocessor_interrupt.decrementer_vector_target`.
pub(crate) fn returns(
    request: &HypercallRequest,
    firmware: Option<&str>,
    groups: &GroupStates,
    storage: &GuestMemory,
    msrs: &SavedMsrs,
    running: &RunningThreads,
    mut answer: HypercallAnswer,
) -> HypercallDisposition {
    let caller = request.thread.filter(|_| !answer.pauses_caller);
    let window =
        firmware.is_some_and(|fw| opens_interrupts(fw, request.number, request.problem_state));
    answer.clears_decrementer = window
        && caller
            .and_then(|thread| running.of(thread))
            .is_some_and(|registers| clears_decrementer(registers.decrementer));
    // The IIC merges a second interrupt of the same priority into the
    // pending one [CBE-Handbook p:268 s:9.6.2.4], so a thread takes one.
    let mut signalled: Vec<u8> = answer.changes.iter().filter_map(signalled_thread).collect();
    signalled.sort_unstable();
    signalled.dedup();
    let tested = matches!(answer.path, ReturnPath::Table(_));
    let Some(ppe_id) = firmware.and_then(game_os_logical_ppe_id).filter(|_| tested) else {
        if signalled.is_empty() {
            return HypercallDisposition::Answered(answer);
        }
        return UnmodelledError::new(
            "an interprocessor interrupt from a call whose return makes no shadow test",
        )
        .refusal(request);
    };
    let test = ReturnTest {
        after: groups.interrupt().after(&answer.changes),
        paused: groups.interrupt().paused(),
        ppe_id,
        storage,
        msrs,
        running,
    };
    let woken: Vec<u8> = answer.changes.iter().filter_map(woken_thread).collect();
    let deliveries = test
        .deliveries(caller, &woken)
        .and_then(|delivered| Ok((delivered, test.interrupts(&signalled)?)));
    match deliveries {
        Ok(((external, resumed), interrupted)) => {
            answer.external = external;
            answer.resumed = resumed;
            answer.interrupted = interrupted;
            HypercallDisposition::Answered(answer)
        }
        Err(error) => error.refusal(request),
    }
}

/// The [`ThreadResume`] of the paused thread `thread` that a wake with no
/// call ends.
///
/// The thread returns from `pause` through the vector of the call, so its
/// return makes the shadow test of [`returns`]. The test reads the state
/// that `groups` holds after the wake. A firmware whose logical PPE id no
/// table gives makes no test. The resume writes no DEC; the caller sets
/// [`ThreadResume::clears_decrementer`] for a wake that sets lv1's byte.
///
/// # Errors
///
/// Returns the case that the model does not cover, as [`returns`] refuses
/// it for a woken thread.
pub(crate) fn wake_return(
    thread: u8,
    firmware: Option<&str>,
    groups: &GroupStates,
    storage: &GuestMemory,
    msrs: &SavedMsrs,
) -> Result<ThreadResume, UnmodelledError> {
    let Some(ppe_id) = firmware.and_then(game_os_logical_ppe_id) else {
        return Ok(ThreadResume {
            thread,
            external: None,
            clears_decrementer: false,
        });
    };
    let woken: StateChange = InterruptChange::ThreadWoken(thread).into();
    let running = RunningThreads::default();
    let test = ReturnTest {
        after: groups.interrupt().after(std::slice::from_ref(&woken)),
        paused: groups.interrupt().paused(),
        ppe_id,
        storage,
        msrs,
        running: &running,
    };
    let external = test.delivery(thread)?;
    Ok(ThreadResume {
        thread,
        external,
        clears_decrementer: false,
    })
}

/// The [`ThreadResume`] of each thread that `changes` wake, and the
/// [`ThreadInterrupt`] of each running thread that they signal, for
/// changes that no call gives.
///
/// Each test reads the state that `groups` holds after `changes`, as
/// [`returns`] reads it. With no logical PPE id `ppe_id`, a woken thread's
/// return makes no test.
///
/// # Errors
///
/// Returns the case that the model does not cover, as [`returns`] refuses
/// it for a woken or a signalled thread. A signal with no `ppe_id` is
/// such a case.
pub(crate) fn wake_returns(
    ppe_id: Option<u64>,
    groups: &GroupStates,
    storage: &GuestMemory,
    msrs: &SavedMsrs,
    running: &RunningThreads,
    changes: &[StateChange],
) -> Result<(Vec<ThreadResume>, Vec<ThreadInterrupt>), UnmodelledError> {
    let mut signalled: Vec<u8> = changes.iter().filter_map(signalled_thread).collect();
    signalled.sort_unstable();
    signalled.dedup();
    let woken: Vec<u8> = changes.iter().filter_map(woken_thread).collect();
    let paused = groups.interrupt().paused();
    let Some(ppe_id) = ppe_id else {
        if !signalled.is_empty() {
            return Err(UnmodelledError::new(
                "an interprocessor interrupt at a firmware whose logical PPE id no table gives",
            ));
        }
        let resumed = woken
            .iter()
            .map(|&thread| ThreadResume {
                thread,
                external: None,
                clears_decrementer: resume_clears_decrementer(paused, running, thread),
            })
            .collect();
        return Ok((resumed, Vec::new()));
    };
    let test = ReturnTest {
        after: groups.interrupt().after(changes),
        paused,
        ppe_id,
        storage,
        msrs,
        running,
    };
    let (_, resumed) = test.deliveries(None, &woken)?;
    Ok((resumed, test.interrupts(&signalled)?))
}

/// What the test of each return reads.
struct ReturnTest<'a> {
    /// The interrupt state after the answer's changes.
    after: InterruptGroupState,
    /// The threads that a `pause` held before those changes.
    paused: &'a PausedThreadState,
    /// The logical PPE id of the partition.
    ppe_id: u64,
    /// The caller's real address space, which holds the masks.
    storage: &'a GuestMemory,
    /// The saved MSR of each thread.
    msrs: &'a SavedMsrs,
    /// The registers of each running or paused thread.
    running: &'a RunningThreads,
}

/// Whether the return from `pause` of the woken thread `thread` writes
/// DEC = 0.
///
/// It does so for a decrementer that became negative by the wake; see
/// [`PausedThread::decrementer_expired`]. lv1 wakes the thread, then sends it
/// an interprocessor interrupt. The entry of that interrupt tests the
/// decrementer again, so a decrementer that becomes negative at the wake
/// counts.
///
/// `paused` holds the threads that a `pause` held before the wake. A thread
/// with no slot in `running` keeps its decrementer.
///
/// [`PausedThread::decrementer_expired`]: crate::group::interrupt::pause::PausedThread::decrementer_expired
///
/// Facts: `topic:lv1.dispatch.interprocessor_interrupt`, `lv1.interrupt.raise_function.5`,
/// `lv1.did_update_interrupt_mask.raise_also_signals_a_paused_thread`,
/// `lv1.interrupt.did_update_interrupt_mask.10`, `lv1.interrupt.did_update_interrupt_mask.12`.
fn resume_clears_decrementer(
    paused: &PausedThreadState,
    running: &RunningThreads,
    thread: u8,
) -> bool {
    match (paused.thread(thread), running.of(thread)) {
        (Some(paused), Some(registers)) => paused.decrementer_expired(registers.time_base),
        _ => false,
    }
}

impl ReturnTest<'_> {
    /// The external interrupt of the return of `thread`, or `None`.
    fn delivery(&self, thread: u8) -> Result<Option<ExternalRaise>, UnmodelledError> {
        let key = IrqStateBitmapKey {
            ppe_id: self.ppe_id,
            thread,
        };
        if !unmasked(self.after.bitmaps(), key, self.storage)? {
            return Ok(None);
        }
        let msr = self.msrs.of(thread).ok_or(UnmodelledError::new(
            "an external interrupt on the return to a thread whose unit gives no saved MSR",
        ))?;
        external_raise(msr).map(Some)
    }

    /// The interrupt of the return of `caller`, and the [`ThreadResume`]
    /// of each thread in `woken`; see [`resume_clears_decrementer`].
    fn deliveries(
        &self,
        caller: Option<u8>,
        woken: &[u8],
    ) -> Result<(Option<ExternalRaise>, Vec<ThreadResume>), UnmodelledError> {
        let external = match caller {
            Some(thread) => self.delivery(thread)?,
            None => None,
        };
        let resumed = woken
            .iter()
            .map(|&thread| {
                let external = self.delivery(thread)?;
                Ok(ThreadResume {
                    thread,
                    external,
                    clears_decrementer: resume_clears_decrementer(
                        self.paused,
                        self.running,
                        thread,
                    ),
                })
            })
            .collect::<Result<Vec<_>, UnmodelledError>>()?;
        Ok((external, resumed))
    }

    /// The [`ThreadInterrupt`] of each running thread in `signalled`.
    fn interrupts(&self, signalled: &[u8]) -> Result<Vec<ThreadInterrupt>, UnmodelledError> {
        signalled
            .iter()
            .map(|&thread| {
                let key = IrqStateBitmapKey {
                    ppe_id: self.ppe_id,
                    thread,
                };
                handler_raise(&self.after, key, self.storage, self.running.of(thread))
            })
            .collect()
    }
}

fn woken_thread(change: &StateChange) -> Option<u8> {
    match change {
        StateChange::Interrupt(change) => match **change {
            InterruptChange::ThreadWoken(thread) => Some(thread),
            _ => None,
        },
        _ => None,
    }
}

fn signalled_thread(change: &StateChange) -> Option<u8> {
    match change {
        StateChange::Interrupt(change) => match **change {
            InterruptChange::ThreadSignalled(thread) => Some(thread),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
#[path = "tests/external_tests.rs"]
mod tests;
