//! The data address breakpoint of a logical PPE thread:
//! - the handler of `set_dabr` (hypercall 96);
//! - its DABRX checks and the r3 of a failed check;
//! - what lv1 does with the two values;
//! - the kernel's calls.
//!
//! The handler reads r3, the DABR value, and r4, the DABRX value. It
//! checks only r4, in this order:
//! 1. r4 holds no bit outside [`SET_DABR_DABRX_ALLOWED`], so r4 never
//!    sets HYP.
//! 2. r4 holds a PRIVM bit, one of [`DABRX_PRIVM`].
//!
//! A failed check returns [`SET_DABR_DABRX_R3`] and sets no register.
//! For an r4 that passes both checks, the handler writes r3 to the DABR
//! and r4 to the DABRX of the calling thread. It keeps both values in the
//! caller's lv1 context and returns 0. r4 to r10 return 0.
//!
//! The 4.93 kernel passes [`DABRX_PRO`] in r4.
//!
//! Facts: `topic:lv1.partition.dabr_and_the_dabrx`, `hcall:set_dabr`,
//! `topic:lv1.partition.4_93_kernel_s_calls_of_set_dabr`.

/// The handler of hypercall 96 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetDabrHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `set_dabr` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 96 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const SET_DABR_HANDLERS: &[SetDabrHandler] = &[SetDabrHandler {
    firmware: "4.93",
    handler: 0x2EB4C8,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn set_dabr_handler(firmware: &str) -> Option<&'static SetDabrHandler> {
    SET_DABR_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// DABR\[DAB\], bits 0 to 60: the doubleword address of the breakpoint
/// [PPC-Book3 p:40 s:4.7].
pub const DABR_DAB: u64 = !0x7;

/// DABR\[BT\], bit 61: the value of MSR\[DR\] that a match needs
/// [PPC-Book3 p:40 s:4.7].
pub const DABR_BT: u64 = 0x4;

/// DABR\[DW\], bit 62: a store can match [PPC-Book3 p:40 s:4.7].
pub const DABR_DW: u64 = 0x2;

/// DABR\[DR\], bit 63: a load can match [PPC-Book3 p:40 s:4.7].
pub const DABR_DR: u64 = 0x1;

/// DABRX\[PRO\], bit 63: a match in problem state [PPC-Book3 p:40 s:4.7].
pub const DABRX_PRO: u64 = 0x1;

/// DABRX\[PNH\], bit 62: a match in privileged but non-hypervisor state
/// [PPC-Book3 p:40 s:4.7].
pub const DABRX_PNH: u64 = 0x2;

/// DABRX\[HYP\], bit 61: a match in hypervisor state
/// [PPC-Book3 p:40 s:4.7].
pub const DABRX_HYP: u64 = 0x4;

/// DABRX\[BTI\], bit 60: a match that ignores MSR\[DR\]
/// [PPC-Book3 p:40 s:4.7].
pub const DABRX_BTI: u64 = 0x8;

/// DABRX\[PRIVM\], bits 61 to 63.
pub const DABRX_PRIVM: u64 = DABRX_HYP | DABRX_PNH | DABRX_PRO;

/// The DABRX bits that the handler accepts in r4: BTI, PNH and PRO
/// [OFW-4.93 lv1 a:0x2EB550].
pub const SET_DABR_DABRX_ALLOWED: u64 = DABRX_BTI | DABRX_PNH | DABRX_PRO;

/// The r3 of `set_dabr` for an r4 that fails a check:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r4 marked in the high word
/// [OFW-4.93 lv1 a:0x2EB604-0x2EB610].
///
/// Both checks return this value. As with the virtual UART calls, bit 33
/// marks r4.
pub const SET_DABR_DABRX_R3: u64 = 0x0000_0002_FFFF_FFEF;

/// Whether the handler accepts the DABRX value `dabrx`, by its two
/// checks in order.
pub const fn set_dabr_accepts(dabrx: u64) -> bool {
    dabrx & SET_DABR_DABRX_ALLOWED == dabrx && dabrx & DABRX_PRIVM != 0
}

#[cfg(test)]
#[path = "tests/dabr_tests.rs"]
mod tests;
