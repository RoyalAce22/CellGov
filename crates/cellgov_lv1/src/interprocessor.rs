//! The interprocessor interrupt that lv1 sends to a running thread, and
//! the external interrupt that lv1's handler then raises for it.
//!
//! A raise on a plug of a running thread other than the caller stores
//! priority 0 in the interrupt generation port of that thread. The
//! thread takes the interrupt into lv1 at its next instruction boundary.
//! lv1's handler then tests the thread's status shadow against its mask;
//! see [`cellgov_ps3_abi::lv1::interrupt_mask`].
//!
//! lv1 sends the interrupt also to a thread that is in lv1 itself. The
//! interrupt then waits until lv1 sets `MSR[EE]` on that thread, as the
//! wait loop of a `pause` does, or until the thread's return to the
//! partition.
//!
//! Facts: `topic:lv1.dispatch.interprocessor_interrupt`,
//! `lv1.interrupt.pause_step.wait_loop_window`.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_EE, MSR_HV};
use cellgov_ps3_abi::lv1::interrupt::THREADS_PER_LOGICAL_PPE;
use cellgov_ps3_abi::lv1::interrupt_mask::MEDIATED_UNDELIVERED_PC;
use cellgov_time::GuestTicks;

use crate::answer::{ThreadInterrupt, UnmodelledError};
use crate::group::interrupt::bitmap::IrqStateBitmapKey;
use crate::group::interrupt::raise::unmasked_at;
use crate::group::interrupt::InterruptGroupState;
use crate::return_path::external_raise;

/// The registers that lv1's external interrupt handler reads of a
/// running PPE hardware thread, or of one that a `pause` holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunningThread {
    /// The address of the next instruction that the thread runs in the
    /// partition. If lv1 entered the thread's external vector and the
    /// thread did not run since, this is the vector.
    pub pc: u64,
    /// The thread's MSR at `pc`.
    pub msr: u64,
    /// The thread's decrementer at the time base of [`Self::time_base`].
    pub decrementer: u32,
    /// The time base that the thread's next read gives at the time of the
    /// call.
    pub time_base: u64,
    /// The tick of `pc`: the thread's clock, or the tick of the event when that
    /// is later. The thread takes an interrupt of the event at this tick.
    pub tick: GuestTicks,
}

impl RunningThread {
    /// The first time base, from [`Self::time_base`] on, at which the
    /// thread's decrementer is negative and its exception exists.
    ///
    /// [PPC-Book3 p:81 s:6.3] A Decrementer exception exists while bit 0 of the DEC is 1.
    pub(crate) fn decrementer_expiry(&self) -> u64 {
        if clears_decrementer(self.decrementer) {
            self.time_base
        } else {
            self.time_base
                .saturating_add(u64::from(self.decrementer))
                .saturating_add(1)
        }
    }
}

/// The registers of each PPE hardware thread, by thread.
///
/// A thread has `None` if it neither runs nor stands in a `pause`, or if
/// its unit gives no registers.
///
/// A paused thread's slot gives the time base of its wake. The model
/// signals no paused thread, so its PC and MSR reach no handler.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunningThreads(pub [Option<RunningThread>; THREADS_PER_LOGICAL_PPE as usize]);

impl RunningThreads {
    /// The registers of the thread `thread`, or `None`.
    pub fn of(&self, thread: u8) -> Option<RunningThread> {
        self.0.get(usize::from(thread)).copied().flatten()
    }
}

/// Whether lv1's external interrupt handler writes DEC = 0 for a partition
/// thread whose decrementer reads `decrementer`.
///
/// The handler writes DEC only for a value that is negative as a signed
/// word. The write comes before the shadow test, so it does not depend on
/// the mask.
///
/// Facts: `lv1.dispatch.external_interrupt_handler.2`,
/// `lv1.dispatch.external_interrupt_handler.3`, `lv1.dispatch.external_interrupt_handler.4`.
pub(crate) fn clears_decrementer(decrementer: u32) -> bool {
    (decrementer as i32) < 0
}

/// Resolves what lv1's external interrupt handler does for the running
/// thread `key`.
///
/// Pass the interrupt state `after` with the plug raise already included.
/// If the status shadow and mask share no bit, the handler raises no
/// external interrupt. See [`external_raise`] for the result when they
/// share a bit. The handler runs on the thread itself, so it reads the mask at
/// [`RunningThread::tick`], which can be later than the event's tick.
///
/// # Errors
///
/// Returns the refusal text in these cases:
/// - `running` is `None`.
/// - The thread is in hypervisor state.
/// - The shadow test refuses. See [`unmasked_at`].
/// - `MSR[EE]` is set and the PC is [`MEDIATED_UNDELIVERED_PC`].
/// - [`external_raise`] refuses the MSR.
///
/// Facts: `topic:lv1.dispatch.external_interrupt_raise`,
/// `topic:lv1.dispatch.external_interrupt_handler`, `topic:lv1.dispatch.interprocessor_interrupt`.
pub(crate) fn handler_raise(
    after: &InterruptGroupState,
    key: IrqStateBitmapKey,
    storage: &GuestMemory,
    running: Option<RunningThread>,
) -> Result<ThreadInterrupt, UnmodelledError> {
    let running = running.ok_or(UnmodelledError::new(
        "an interprocessor interrupt to a thread whose unit gives no running registers",
    ))?;
    if running.msr & MSR_HV != 0 {
        return Err(UnmodelledError::new(
            "an interprocessor interrupt to a thread in hypervisor state, for which lv1's \
             handler makes no shadow test",
        ));
    }
    let interrupt = |external| ThreadInterrupt {
        thread: key.thread,
        external,
        clears_decrementer: clears_decrementer(running.decrementer),
    };
    if !unmasked_at(after.bitmaps(), key, storage, running.tick)? {
        return Ok(interrupt(None));
    }
    if running.msr & MSR_EE != 0 && running.pc == MEDIATED_UNDELIVERED_PC {
        return Err(UnmodelledError::new(
            "an interprocessor interrupt to a thread at lv1's trampoline slot 0x28B8, for which \
             lv1's handler enters no vector",
        ));
    }
    let external = external_raise(running.msr)?;
    Ok(interrupt(Some(external)))
}

#[cfg(test)]
#[path = "tests/interprocessor_tests.rs"]
mod tests;
