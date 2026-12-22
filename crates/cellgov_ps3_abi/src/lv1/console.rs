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
//! The workers of 105 to 107 and 109 read one gate byte, and take the
//! same paths. The worker of 231 also reads it; see
//! [`super::console_try_flush`]. With the gate at 2, each worker puts 0
//! in r3 and does nothing else. The 107 worker also puts its input r4 in
//! r4.
//!
//! Each of these hypercalls reaches lv1's memory call thunk. The thunk
//! copies r4 to r10 from its frame. With the gate at 2, the 105, 106 and
//! 109 workers write no word there, and the 107 worker writes only the
//! word of r4. The other registers hold data that lv1 does not set.
//!
//! Facts: `docs/reference/facts/lv1/partition.md`, sections
//! `comm_dev_logical_console_construct`,
//! `comm_dev_logical_console_destruct`, `comm_dev_logical_console_send`,
//! `comm_dev_logical_console_flush`, `The console call workers` and
//! `The memory call thunk`.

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
/// The capture reads the gate at the address that the worker gives.
/// Each firmware listed here is also in [`CONSOLE_DESTRUCT_WORKERS`],
/// [`CONSOLE_CALL_WORKERS`] and
/// [`super::console_try_flush::CONSOLE_TRY_FLUSH_WORKERS`].
pub const CONSOLE_GATE_OFF_FIRMWARE: &[&str] = &["4.93"];

/// Whether a console capture shows the gate off at the firmware version
/// `firmware`.
pub fn console_gate_off(firmware: &str) -> bool {
    CONSOLE_GATE_OFF_FIRMWARE.contains(&firmware)
}

#[cfg(test)]
#[path = "tests/console_tests.rs"]
mod tests;
