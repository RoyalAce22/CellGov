//! The data address breakpoint of a logical PPE thread:
//! - the handler of `set_dabr` (hypercall 96);
//! - its DABRX checks and the r3 of a failed check;
//! - what lv1 does with the two values;
//! - the kernel's calls.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! The DABR holds the breakpoint's doubleword address and its BT, DW and
//! DR bits. The DABRX holds the BTI bit and the three PRIVM bits HYP,
//! PNH and PRO [PPC-Book3 p:40 s:4.7]. Each PPE thread has its own DABR
//! [CBE-Handbook p:250 s:9.5.3.1].
//!
//! # The checks
//!
//! The handler [OFW-4.93 lv1 a:0x2EB4C8] reads r3, the DABR value, and
//! r4, the DABRX value. It checks only r4, in this order:
//! 1. r4 holds no bit outside [`SET_DABR_DABRX_ALLOWED`]
//!    [OFW-4.93 lv1 a:0x2EB550-0x2EB55C]. So r4 never sets HYP.
//! 2. r4 holds a PRIVM bit, one of [`DABRX_PRIVM`]
//!    [OFW-4.93 lv1 a:0x2EB560-0x2EB568].
//!
//! A failed check returns [`SET_DABR_DABRX_R3`] and sets no register.
//! The handler does not check r3.
//!
//! # The set
//!
//! For an r4 that passes both checks, the handler calls the set routine
//! with the caller's lv1 context, r3 and r4
//! [OFW-4.93 lv1 a:0x2EB56C-0x2EB580]. The routine does these steps
//! [OFW-4.93 lv1 a:0x2C3780-0x2C3790]:
//! 1. It writes r3 to the DABR and r4 to the DABRX of the calling thread.
//! 2. It keeps r3 at +384 and r4 at +392 of the caller's lv1 context.
//!
//! The handler then returns 0 [OFW-4.93 lv1 a:0x2EB57C]. It returns the
//! r3 that it builds in r31 [OFW-4.93 lv1 a:0x2EB5E8], and writes no
//! return slot. The vector's entry zeroes the slots
//! [OFW-4.93 lv1 a:0x0C08], so r4 to r10 return 0.
//!
//! # The kernel's calls
//!
//! The 4.93 kernel calls `set_dabr` as it switches to a thread whose
//! DABR value differs from the last value it set. Each call passes the
//! thread's value in r3 and [`DABRX_PRO`] in r4:
//! - [OFW-4.93 lv2_kernel a:0x8000000000276178-0x8000000000276198];
//! - [OFW-4.93 lv2_kernel a:0x8000000000276AD8-0x8000000000276AF8].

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
