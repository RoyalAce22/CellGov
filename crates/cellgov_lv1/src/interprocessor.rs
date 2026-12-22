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
//! interrupt then waits until the thread's return to the partition.
//!
//! Facts: `topic:lv1.dispatch.interprocessor_interrupt`.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_EE, MSR_HV};
use cellgov_ps3_abi::lv1::interrupt::THREADS_PER_LOGICAL_PPE;
use cellgov_ps3_abi::lv1::interrupt_mask::MEDIATED_UNDELIVERED_PC;

use crate::answer::UnmodelledError;
use crate::group::interrupt::bitmap::IrqStateBitmapKey;
use crate::group::interrupt::raise::unmasked;
use crate::group::interrupt::InterruptGroupState;
use crate::return_path::{external_raise, ExternalRaise};

/// The registers that lv1's external interrupt handler reads of a
/// running PPE hardware thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunningThread {
    /// The address of the next instruction that the thread runs.
    pub pc: u64,
    /// The thread's MSR.
    pub msr: u64,
    /// The thread's decrementer at the time of the call.
    pub decrementer: u32,
    /// Whether the thread is in lv1 after the answer of its own call.
    /// Its return then goes to `pc` with `msr`.
    pub returning: bool,
}

/// The registers of each PPE hardware thread, by thread, or `None` for a
/// thread whose unit does not run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunningThreads(pub [Option<RunningThread>; THREADS_PER_LOGICAL_PPE as usize]);

impl RunningThreads {
    /// The registers of the thread `thread`, or `None`.
    pub fn of(&self, thread: u8) -> Option<RunningThread> {
        self.0.get(usize::from(thread)).copied().flatten()
    }
}

/// Resolves the external interrupt that lv1 raises for the running thread `key`.
///
/// Pass the interrupt state `after` with the plug raise already included.
/// If the status shadow and mask share no bit, returns `None`.
/// See [`external_raise`] for the result when they share a bit.
///
/// # Errors
///
/// Returns the refusal text in these cases:
/// - `running` is `None`.
/// - The thread is in hypervisor state.
/// - The decrementer is negative.
/// - The shadow test refuses. See [`unmasked`].
/// - The shadow test finds a bit for a returning thread with `MSR[EE]` set.
///   CellGov does not record whether its own return already entered the vector.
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
) -> Result<Option<ExternalRaise>, UnmodelledError> {
    let running = running.ok_or(UnmodelledError::new(
        "an interprocessor interrupt to a thread whose unit gives no running registers",
    ))?;
    if running.msr & MSR_HV != 0 {
        return Err(UnmodelledError::new(
            "an interprocessor interrupt to a thread in hypervisor state, for which lv1's \
             handler makes no shadow test",
        ));
    }
    if (running.decrementer as i32) < 0 {
        return Err(UnmodelledError::new(
            "an interprocessor interrupt to a thread whose decrementer is negative, which lv1's \
             handler resets",
        ));
    }
    if !unmasked(after.bitmaps(), key, storage)? {
        return Ok(None);
    }
    if running.returning && running.msr & MSR_EE != 0 {
        return Err(UnmodelledError::new(
            "an interprocessor interrupt that raises an external interrupt on a returning \
             thread with EE set, whose own return CellGov does not record",
        ));
    }
    if running.msr & MSR_EE != 0 && running.pc == MEDIATED_UNDELIVERED_PC {
        return Err(UnmodelledError::new(
            "an interprocessor interrupt to a thread at lv1's trampoline slot 0x28B8, for which \
             lv1's handler enters no vector",
        ));
    }
    external_raise(running.msr).map(Some)
}

#[cfg(test)]
#[path = "tests/interprocessor_tests.rs"]
mod tests;
