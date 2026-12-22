//! The pause of a logical PPE thread:
//! - the handler of `pause` (hypercall 9);
//! - its mode check and the r3 of a failed check;
//! - when lv1 pauses the calling thread, and what wakes it.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! The handler reads one input, r3, the mode:
//! - [`PAUSE_MODE_DECREMENTER_WAKES`] lets a decrementer interrupt wake
//!   the thread;
//! - [`PAUSE_MODE_DECREMENTER_IGNORED`] does not.
//!
//! The handler returns 0 in r4 to r10, and r3 = 0 for a mode that passes
//! the check.
//!
//! The call ends with no pause in these cases:
//! - The mode is 0, and a decrementer interrupt of the thread is pending.
//! - The thread's status shadow and its mask share a set bit. The return
//!   path of lv1 makes the same test for the external interrupt; see
//!   [`super::interrupt_mask`].
//!
//! Otherwise lv1 pauses the thread. An interrupt on an unmasked plug wakes
//! it. For mode 0, a decrementer interrupt also wakes it, as Linux's
//! `ps3_power_save` describes the modes. The 4.93 kernel's idle thread
//! calls `pause` with mode 0 in a loop.
//!
//! Facts: `docs/reference/facts/lv1/interrupt.md`, sections `pause`,
//! `The pause step`, `The test of the shadow against the mask` and
//! ``The 4.93 kernel's call of `pause` ``;
//! `docs/reference/facts/lv1/dispatch.md`, section
//! `The decrementer wake`.

/// The handler of hypercall 9 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PauseHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `pause` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 9 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const PAUSE_HANDLERS: &[PauseHandler] = &[PauseHandler {
    firmware: "4.93",
    handler: 0x2EB618,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn pause_handler(firmware: &str) -> Option<&'static PauseHandler> {
    PAUSE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The mode in which a decrementer interrupt wakes the paused thread.
pub const PAUSE_MODE_DECREMENTER_WAKES: u64 = 0;

/// The mode in which a decrementer interrupt does not wake the paused
/// thread.
pub const PAUSE_MODE_DECREMENTER_IGNORED: u64 = 1;

/// The r3 of `pause` for a mode other than 0 and 1:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3 marked in the high word
/// [OFW-4.93 lv1 a:0x2EB784-0x2EB794].
///
/// As with `allocate_memory`, bit 32 marks r3.
///
/// Facts: `docs/reference/facts/lv1/interrupt.md`, section `pause`.
pub const PAUSE_MODE_R3: u64 = 0x0000_0001_FFFF_FFEF;

#[cfg(test)]
#[path = "tests/pause_tests.rs"]
mod tests;
