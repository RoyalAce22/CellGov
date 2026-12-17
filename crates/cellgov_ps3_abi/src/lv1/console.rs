//! The logical console calls of lv1:
//! - the worker of `lv1_comm_dev_logical_console_destruct` (hypercall
//!   106);
//! - the workers of the construct (105), the send (107) and the flush
//!   (109);
//! - the console gate that the workers of the family read;
//! - the gate on the reference console.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! Hypercall 106 reaches lv1's memory call thunk [OFW-4.93 lv1 a:0x2C89CC].
//! The console family's array gives 106 its descriptor
//! [OFW-4.93 lv1 a:0x363990-0x36399F], and the descriptor names the
//! worker [OFW-4.93 lv1 a:0x350D48].
//!
//! The worker reads the console id from the thunk's frame, then reads
//! the gate byte [OFW-4.93 lv1 a:0x312FE8-0x313010]. The address of the
//! byte is in the TOC slot [OFW-4.93 lv1 a:0x359C48]. The worker takes
//! one of these paths:
//! - Gate 1: it destructs the console [OFW-4.93 lv1 a:0x3123D8] and puts
//!   that status in r3 [OFW-4.93 lv1 a:0x313040-0x31304C].
//! - Gate 2: it puts 0 in r3 and does nothing else
//!   [OFW-4.93 lv1 a:0x313070-0x313090].
//! - Any other value: it looks up the name in the TOC slot
//!   [OFW-4.93 lv1 a:0x359C50], `sys.dbgcard.dgbe`
//!   [OFW-4.93 lv1 a:0x326F20]. When the lookup leaves its out word at 6,
//!   the worker sets the gate to 2 and takes that path
//!   [OFW-4.93 lv1 a:0x313014-0x31306C]. Otherwise it sets the gate to 1.
//!
//! Hypercalls 105, 107 and 109 also reach the thunk. The console family's
//! array gives each its descriptor:
//! - 105: [OFW-4.93 lv1 a:0x363980-0x36398F], which names the worker
//!   [OFW-4.93 lv1 a:0x350C88-0x350C8F].
//! - 107: [OFW-4.93 lv1 a:0x3639A0-0x3639AF], which names the worker
//!   [OFW-4.93 lv1 a:0x350D30-0x350D37].
//! - 109: [OFW-4.93 lv1 a:0x3639C0-0x3639CF], which names the worker
//!   [OFW-4.93 lv1 a:0x350D90-0x350D97].
//!
//! Each of the three workers reads the gate byte through the TOC slot of
//! the 106 worker, and takes the same paths:
//! - 105 reads it at [OFW-4.93 lv1 a:0x312720-0x312778].
//! - 107 reads it at [OFW-4.93 lv1 a:0x312EF0-0x312F30].
//! - 109 reads it at [OFW-4.93 lv1 a:0x313288-0x3132B0].
//!
//! With the gate at 2:
//! - 105 puts 0 in r3 [OFW-4.93 lv1 a:0x312800-0x312814].
//! - 107 puts 0 in r3 and its input r4 in r4
//!   [OFW-4.93 lv1 a:0x312FA8-0x312FB4].
//! - 109 puts 0 in r3 [OFW-4.93 lv1 a:0x313314-0x313320].
//!
//! The worker of 231 also reads the byte; see [`super::console_try_flush`].
//!
//! The thunk copies r4 to r10 from its frame
//! [OFW-4.93 lv1 a:0x2C8B14-0x2C8B34]. With the gate at 2, the 105, 106
//! and 109 workers write no word there, and the 107 worker writes only
//! the word of r4. The other registers hold data that lv1 does not set.

use super::call::{LOGICAL_CONSOLE_CONSTRUCT, LOGICAL_CONSOLE_FLUSH, LOGICAL_CONSOLE_SEND};

/// The hypercall 106 worker in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsoleDestructWorker {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The memory call descriptor of hypercall 106.
    pub descriptor: u32,
    /// The address of the worker that the descriptor names.
    pub worker: u32,
    /// The address of the console gate byte.
    pub gate: u32,
}

/// Each firmware whose lv1 image shows the worker, ascending.
///
/// The descriptor is the entry of hypercall 106 in the live 4.93 memory
/// call table ([`super::table::LIVE_TABLE_CAPTURE`]).
pub const CONSOLE_DESTRUCT_WORKERS: &[ConsoleDestructWorker] = &[ConsoleDestructWorker {
    firmware: "4.93",
    descriptor: 0x350D48,
    worker: 0x312FDC,
    gate: 0x374000,
}];

/// The worker of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn console_destruct_worker(firmware: &str) -> Option<&'static ConsoleDestructWorker> {
    CONSOLE_DESTRUCT_WORKERS
        .iter()
        .find(|worker| worker.firmware == firmware)
}

/// The worker of hypercall 105, 107 or 109 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConsoleCallWorker {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The hypercall number.
    pub number: u64,
    /// The memory call descriptor of the hypercall.
    pub descriptor: u32,
    /// The address of the worker that the descriptor names.
    pub worker: u32,
}

/// Each worker of 105, 107 and 109 that an lv1 image read shows, by
/// firmware and then by number, ascending.
///
/// Each descriptor is the entry of its number in the live 4.93 memory
/// call table ([`super::table::LIVE_TABLE_CAPTURE`]).
pub const CONSOLE_CALL_WORKERS: &[ConsoleCallWorker] = &[
    ConsoleCallWorker {
        firmware: "4.93",
        number: LOGICAL_CONSOLE_CONSTRUCT,
        descriptor: 0x350C88,
        worker: 0x312714,
    },
    ConsoleCallWorker {
        firmware: "4.93",
        number: LOGICAL_CONSOLE_SEND,
        descriptor: 0x350D30,
        worker: 0x312EE4,
    },
    ConsoleCallWorker {
        firmware: "4.93",
        number: LOGICAL_CONSOLE_FLUSH,
        descriptor: 0x350D90,
        worker: 0x31327C,
    },
];

/// The worker of hypercall `number` in the firmware version `firmware`,
/// or `None` when no lv1 image read shows it.
pub fn console_call_worker(firmware: &str, number: u64) -> Option<&'static ConsoleCallWorker> {
    CONSOLE_CALL_WORKERS
        .iter()
        .find(|worker| worker.firmware == firmware && worker.number == number)
}

/// The gate value that makes each console call a no-op: the value the
/// worker stores when the name lookup fails.
pub const CONSOLE_GATE_OFF: u8 = 2;

/// The console capture of the gate byte on the reference console.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method.
pub const CONSOLE_GATE_CAPTURE: &str = "lv1_console_gate";

/// Each firmware at which the capture [`CONSOLE_GATE_CAPTURE`] reads the
/// gate as [`CONSOLE_GATE_OFF`], ascending.
///
/// The capture reads the gate at the address that the worker gives, so
/// [`CONSOLE_DESTRUCT_WORKERS`] holds each firmware listed here.
/// [`CONSOLE_CALL_WORKERS`] and
/// [`super::console_try_flush::CONSOLE_TRY_FLUSH_WORKERS`] also hold
/// each of them.
pub const CONSOLE_GATE_OFF_FIRMWARE: &[&str] = &["4.93"];

/// Whether a console capture shows the gate off at the firmware version
/// `firmware`.
pub fn console_gate_off(firmware: &str) -> bool {
    CONSOLE_GATE_OFF_FIRMWARE.contains(&firmware)
}

#[cfg(test)]
#[path = "tests/console_tests.rs"]
mod tests;
