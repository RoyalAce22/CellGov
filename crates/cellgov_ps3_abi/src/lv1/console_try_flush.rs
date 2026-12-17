//! The worker of `lv1_comm_dev_logical_console_try_flush` (hypercall
//! 231): the code of the 109 worker, with a different flag to the
//! console flush.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! Hypercall 231 reaches lv1's memory call thunk, as 106 does. The
//! console family's array gives 231 its descriptor
//! [OFW-4.93 lv1 a:0x3639D0-0x3639DF], and the descriptor names the
//! worker [OFW-4.93 lv1 a:0x350D78-0x350D7F] and the TOC of the 106
//! worker [OFW-4.93 lv1 a:0x350D80-0x350D87].
//!
//! The worker reads the console gate byte that the 106 worker reads
//! [OFW-4.93 lv1 a:0x3131CC-0x3131F4], and takes the same paths; see
//! [`super::console`]:
//! - Gate 2: it puts 0 in r3 and does nothing else
//!   [OFW-4.93 lv1 a:0x313258-0x313264].
//! - Gate 1: it calls the console flush with flag 0
//!   [OFW-4.93 lv1 a:0x313224-0x31322C] and puts that status in r3.
//!   The 109 worker is the same code, but it passes flag 1
//!   [OFW-4.93 lv1 a:0x3132E0-0x3132E8].
//!
//! The worker writes no word to r4 to r10, so those registers hold data
//! that lv1 does not set.

/// The hypercall 231 worker in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsoleTryFlushWorker {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The memory call descriptor of hypercall 231.
    pub descriptor: u32,
    /// The address of the worker that the descriptor names.
    pub worker: u32,
}

/// Each firmware whose lv1 image shows the worker, ascending.
///
/// The descriptor is the entry of hypercall 231 in the live 4.93 memory
/// call table ([`super::table::LIVE_TABLE_CAPTURE`]).
pub const CONSOLE_TRY_FLUSH_WORKERS: &[ConsoleTryFlushWorker] = &[ConsoleTryFlushWorker {
    firmware: "4.93",
    descriptor: 0x350D78,
    worker: 0x3131C0,
}];

/// The worker of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn console_try_flush_worker(firmware: &str) -> Option<&'static ConsoleTryFlushWorker> {
    CONSOLE_TRY_FLUSH_WORKERS
        .iter()
        .find(|worker| worker.firmware == firmware)
}
