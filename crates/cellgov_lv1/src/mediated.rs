//! The take of a mediated external interrupt: whether lv1's handler
//! enters the thread's vector with the registers that the PPU gave it,
//! or returns the thread to the interrupted address.
//!
//! A thread takes the interrupt after a return set LPCR\[MER\] for it;
//! see [`crate::ExternalRaise::Mediated`]. lv1's handler then tests the
//! status shadow and the mask again; see
//! [`cellgov_ps3_abi::lv1::interrupt_mask`].
//!
//! The handler also reads these bytes of the thread's lv1 context. While
//! the thread runs guest code, they hold these values:
//! - +1825, the pause flag, is clear. A `pause` sets it, and the wake
//!   clears it.
//! - +1833 is clear. lv1 sets it only inside a bracket of its own code,
//!   and no image read shows a return to guest code inside an open
//!   bracket; see [`cellgov_ps3_abi::lv1::interrupt_mask`].
//! - +1832 is clear. No image read shows a path from a hypercall handler or
//!   the external interrupt handler to a write of this byte.
//! - +1826 is clear. It asks the thread to switch to another lv1
//!   context. CellGov's hypervisor runs one context on each hardware
//!   thread, so it makes no such request.
//!
//! Facts: `topic:lv1.dispatch.external_interrupt_handler`,
//! `topic:lv1.dispatch.own_kernel_context_byte`, `lv1.interrupt.pause_step.5`,
//! `lv1.interrupt.raise_function.5`.

use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::ppu_interrupt::SRR1_INTERRUPT_INFO;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_HV, MSR_INTERRUPT_CLEARED};
use cellgov_ps3_abi::lv1::interrupt_mask::{
    EXTERNAL_INTERRUPT_MSR_CLEARED, MEDIATED_UNDELIVERED_PC,
};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;

use crate::answer::{HypercallRefusal, UnmodelledError};
use crate::group::interrupt::bitmap::IrqStateBitmapKey;
use crate::group::interrupt::raise::unmasked;
use crate::group::interrupt::InterruptGroupState;
use crate::interprocessor::clears_decrementer;

/// A thread's take of a mediated external interrupt, from the interrupt
/// record of its unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediatedTake {
    /// The unit that took the interrupt.
    pub unit: UnitId,
    /// The PPE hardware thread of the unit, or `None`.
    pub thread: Option<u8>,
    /// The SRR0 that the take set.
    pub srr0: u64,
    /// The SRR1 that the take set.
    pub srr1: u64,
    /// The thread's decrementer at the take, or `None`.
    pub decrementer: Option<u32>,
}

/// Where lv1's handler sends a thread after a mediated take that the
/// model covers.
///
/// The handler's LPCR reload clears LPCR\[MER\] before its shadow test.
/// Both outcomes then leave through one `hrfid` tail, which restores
/// HSRR0, HSRR1, SRR0 and SRR1 unless the vector entry changed them.
///
/// In each outcome, `clears_decrementer` is true when the handler writes
/// DEC = 0, as it does for a negative decrementer.
///
/// Facts: `topic:lv1.dispatch.external_interrupt_handler`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediatedEntry {
    /// The shadow test finds a bit. The handler enters the thread's
    /// external interrupt vector with SRR0 = the interrupted address and
    /// SRR1 = the saved HSRR1 [OFW-4.93 lv1 a:0x1AD4]
    /// [OFW-4.93 lv1 a:0x188C-0x18C0].
    Vector {
        /// Whether the handler writes DEC = 0.
        clears_decrementer: bool,
    },
    /// The shadow test finds no bit, so the handler skips the vector
    /// entry [OFW-4.93 lv1 a:0x1A84-0x1AD4]. The thread resumes at the
    /// interrupted address with the MSR that `hrfid` takes from the saved
    /// HSRR1. SRR0 and SRR1 keep their values from before the take.
    Resume {
        /// Whether the handler writes DEC = 0.
        clears_decrementer: bool,
    },
}

/// Where lv1's handler sends the thread of `take`.
///
/// The test reads the interrupt state `interrupt` and the masks in
/// `storage`, the thread's real address space.
///
/// # Errors
///
/// Returns [`HypercallRefusal::MediatedExternal`] for a take that the
/// model does not cover; see [`check`].
pub(crate) fn take_entry(
    take: &MediatedTake,
    firmware: Option<&str>,
    interrupt: &InterruptGroupState,
    storage: &GuestMemory,
) -> Result<MediatedEntry, HypercallRefusal> {
    check(take, firmware, interrupt, storage).map_err(|error| HypercallRefusal::MediatedExternal {
        unit: take.unit,
        pc: take.srr0,
        what: error.what,
    })
}

/// Tests `take` in the order of lv1's handler, and returns where the
/// handler sends the thread.
///
/// The decrementer steps come before the shadow test. Only a take whose
/// shadow test finds a bit reaches the vector entry, so only such a take
/// gets the checks of the trampoline slot and of MSR bits 48 to 63.
///
/// # Errors
///
/// Returns the case of `take` that the model does not cover:
/// - No table gives the firmware's logical PPE id.
/// - The take's unit runs no PPE hardware thread.
/// - The MSR holds HV. CellGov's partition never enters hypervisor state.
/// - The take's unit gives no decrementer.
/// - The shadow test finds a bit, and SRR0 is [`MEDIATED_UNDELIVERED_PC`].
///   The handler enters no vector.
/// - The shadow test finds a bit, and the MSR holds a bit of 48 to 63 that
///   the PPU's interrupt entry keeps. lv1 clears it in the vector's MSR.
///
/// Facts: `topic:lv1.dispatch.external_interrupt_handler`.
fn check(
    take: &MediatedTake,
    firmware: Option<&str>,
    interrupt: &InterruptGroupState,
    storage: &GuestMemory,
) -> Result<MediatedEntry, UnmodelledError> {
    let ppe_id = firmware
        .and_then(game_os_logical_ppe_id)
        .ok_or(UnmodelledError::new(
            "a take at a firmware whose logical PPE id no table gives",
        ))?;
    let thread = take.thread.ok_or(UnmodelledError::new(
        "a take on a unit that runs no PPE hardware thread",
    ))?;
    let msr = take.srr1 & !SRR1_INTERRUPT_INFO;
    if msr & MSR_HV != 0 {
        return Err(UnmodelledError::new(
            "a take in hypervisor state, which lv1 treats as an interrupt of its own",
        ));
    }
    let decrementer = take.decrementer.ok_or(UnmodelledError::new(
        "a take on a unit that gives no decrementer",
    ))?;
    let clears_decrementer = clears_decrementer(decrementer);
    let key = IrqStateBitmapKey { ppe_id, thread };
    if !unmasked(interrupt.bitmaps(), key, storage)? {
        return Ok(MediatedEntry::Resume { clears_decrementer });
    }
    if take.srr0 == MEDIATED_UNDELIVERED_PC {
        return Err(UnmodelledError::new(
            "a take at lv1's trampoline slot 0x28B8, for which lv1's handler enters no vector",
        ));
    }
    if msr & EXTERNAL_INTERRUPT_MSR_CLEARED & !MSR_INTERRUPT_CLEARED != 0 {
        return Err(UnmodelledError::new(
            "a take whose MSR holds a bit of 48 to 63 that lv1 clears and the PPU's interrupt \
             entry keeps",
        ));
    }
    Ok(MediatedEntry::Vector { clears_decrementer })
}

#[cfg(test)]
#[path = "tests/mediated_tests.rs"]
mod tests;
