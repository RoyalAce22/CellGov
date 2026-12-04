//! What a transfer reaches inside one slot of the SPU thread window.
//!
//! Each slot holds one thread's local store, then its problem-state
//! registers. Of those registers, a 4-byte put reaches the two
//! signal-notification registers and the inbound mailbox. The caller
//! resolves the slot to a unit; this module classifies the offset.
//!
//! [CBEA p:37 s:3.2] a local store can be aliased into the main storage domain.
//! [CBEA p:38 s:3.2.1] an MFC effective address can name an aliased local store, its own included.

use cellgov_ps3_abi::hw::spu::{
    SPU_IN_MBOX_OFFSET, SPU_LS_SIZE, SPU_SIG_NOTIFY_1_OFFSET, SPU_SIG_NOTIFY_2_OFFSET,
};
use cellgov_ps3_abi::lv2::spu::thread_window;

use crate::{DmaDirection, MfcCommandError};

/// Where a transfer lands inside one slot of the SPU thread window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowSlotTarget {
    /// A range of the slot's local store, from `lsa`.
    LocalStore {
        /// The local-store address of the transfer's first byte.
        lsa: u32,
    },
    /// The slot's first signal-notification register.
    Signal1,
    /// The slot's second signal-notification register.
    Signal2,
    /// The slot's inbound mailbox.
    InboundMailbox,
}

/// Classify a transfer of `len` bytes at `offset` into its window slot.
///
/// A transfer that ends inside the local store reaches it in either
/// direction. Otherwise only a 4-byte put reaches a register.
///
/// # Errors
///
/// [`MfcCommandError::DataStorage`] at `ea` when the transfer reaches no
/// local-store range and no register a put can write.
#[inline]
pub fn classify_window_offset(
    offset: u64,
    len: u64,
    direction: DmaDirection,
    ea: u64,
) -> Result<WindowSlotTarget, MfcCommandError> {
    if offset
        .checked_add(len)
        .is_some_and(|end| end <= SPU_LS_SIZE as u64)
    {
        return Ok(WindowSlotTarget::LocalStore { lsa: offset as u32 });
    }
    let refused = MfcCommandError::DataStorage { ea };
    if direction != DmaDirection::Put || len != 4 {
        return Err(refused);
    }
    let register = offset.checked_sub(thread_window::PROBLEM_STATE);
    match register.and_then(|r| u32::try_from(r).ok()) {
        Some(SPU_SIG_NOTIFY_1_OFFSET) => Ok(WindowSlotTarget::Signal1),
        Some(SPU_SIG_NOTIFY_2_OFFSET) => Ok(WindowSlotTarget::Signal2),
        Some(SPU_IN_MBOX_OFFSET) => Ok(WindowSlotTarget::InboundMailbox),
        _ => Err(refused),
    }
}

#[cfg(test)]
#[path = "tests/window_tests.rs"]
mod tests;
