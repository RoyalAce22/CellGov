//! The event receive port of a partition:
//! - the handlers of `construct_event_receive_port` (hypercall 18) and
//!   `destruct_event_receive_port` (hypercall 19);
//! - the port fields that later interrupt calls read;
//! - the port id of each call of the GameOS kernel's boot.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! `construct_event_receive_port` reads no input register. It returns
//! the port id in r4, and 0 in r5 to r10. It returns
//! `LV1_RESOURCE_SHORTAGE` (-2), zero-extended, when lv1 cannot allocate
//! the port or the object table holds no free id.
//!
//! The port id is the first free id of the partition's object table. The
//! logical PPE and the virtual address spaces take their ids from the
//! same table; see [`super::ppe`] and [`super::address_space`].
//!
//! Later interrupt calls read these port fields:
//! - +128 holds the port's connection, 0 for no connection.
//! - +144 holds the bit number of the connected plug, 0 at first.
//! - +148 is 1 while the port is live.
//! - +149 is the pending byte, 0 at first.
//!
//! `destruct_event_receive_port` returns 0 in r4 to r10. A destruct
//! disconnects the port from its plug, clears +148 and clears the port's
//! slot of the object table. It leaves a connection of
//! `connect_interrupt_event_receive_port` in place. The answers of later
//! calls on that connection depend on each reference that lv1 holds to
//! the port.
//!
//! Facts: `docs/reference/facts/lv1/interrupt.md`, sections
//! `construct_event_receive_port`, `The port id`, `The port fields`,
//! `The reads of a port by later calls`, `destruct_event_receive_port`,
//! `The destroy function of a port` and
//! `The connection of a destroyed port`.

use crate::lv1::status::{zero_extended, LV1_NO_ENTRY};

/// The handlers of hypercalls 18 and 19 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventReceivePortHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `construct_event_receive_port` handler.
    pub handler: u32,
    /// The address of the `destruct_event_receive_port` handler.
    pub destruct: u32,
}

/// Each firmware whose lv1 image shows the handlers, ascending.
///
/// The addresses are the entries of hypercalls 18 and 19 in the live 4.93
/// hypercall table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const EVENT_RECEIVE_PORT_HANDLERS: &[EventReceivePortHandler] = &[EventReceivePortHandler {
    firmware: "4.93",
    handler: 0x2EF424,
    destruct: 0x2EF31C,
}];

/// The r3 of `destruct_event_receive_port` when r3 names no event receive
/// port: `LV1_NO_ENTRY` (-6), with r3 marked in bit 32
/// [OFW-4.93 lv1 a:0x2E22A0-0x2E22AC].
///
/// The function returns it for each failed check of its lookup and
/// changes no state.
pub const EVENT_PORT_DESTRUCT_NO_ENTRY_R3: u64 = (1 << 32) | zero_extended(LV1_NO_ENTRY);

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn event_receive_port_handler(firmware: &str) -> Option<&'static EventReceivePortHandler> {
    EVENT_RECEIVE_PORT_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// One `construct_event_receive_port` call of the GameOS kernel, and the
/// port id that lv1 gave it on the console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsPortCall {
    /// The hardware thread that makes the call.
    pub thread: u8,
    /// The address of the call's `sc`.
    pub sc: u64,
    /// The port id in r4 of lv1's answer.
    pub id: u64,
}

/// The `construct_event_receive_port` calls of the GameOS kernel's boot at
/// one firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsPortCalls {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// Each call, in the order of its port id.
    pub calls: &'static [GameOsPortCall],
}

/// The call in the setup of a hardware thread's record
/// [OFW-4.93 lv2_kernel a:0x8000000000007d8c].
const RECORD_SC: u64 = 0x8000_0000_0000_7d8c;
/// Call A of a hardware thread's start
/// [OFW-4.93 lv2_kernel a:0x80000000002656d0].
const START_A_SC: u64 = 0x8000_0000_0026_56d0;
/// Call B of a hardware thread's start
/// [OFW-4.93 lv2_kernel a:0x8000000000265784].
const START_B_SC: u64 = 0x8000_0000_0026_5784;
/// Call C of a hardware thread's start
/// [OFW-4.93 lv2_kernel a:0x8000000000265840].
const START_C_SC: u64 = 0x8000_0000_0026_5840;
/// The call in the kernel's create function of its boot logical SPE
/// [OFW-4.93 lv2_kernel a:0x800000000004f218].
const SPE_SC: u64 = 0x8000_0000_0004_f218;
/// The call in the kernel's function that a thread's start calls with
/// the thread's record [OFW-4.93 lv2_kernel a:0x8000000000027d20].
const RECORD_START_SC: u64 = 0x8000_0000_0002_7d20;
/// The call in the kernel's function that makes the network device's
/// interrupt port [OFW-4.93 lv2_kernel a:0x80000000000a28e0].
const NETWORK_SC: u64 = 0x8000_0000_000a_28e0;
/// The call in the kernel's port setup of an interrupt object of type 2
/// [OFW-4.93 lv2_kernel a:0x8000000000096494].
const STORAGE_SC: u64 = 0x8000_0000_0009_6494;

/// The console capture of the port id that the kernel keeps at +0x38 of
/// each thread's record.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const RECORD_PORT_CAPTURE: &str = "lv2_record_port_ids";

/// The console capture of the port that lv1 connects to the network
/// device's interrupt, and of the port's id.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const NETWORK_PORT_CAPTURE: &str = "lv1_network_port_id";

/// The console capture of the port that lv1 connects to the storage
/// bus's interrupt for the game OS partition, and of the port's id.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const STORAGE_PORT_CAPTURE: &str = "lv1_storage_port_id";

/// The console capture of the port that lv1 connects to each storage
/// device for the game OS partition, and of each port's id.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const STORAGE_DEVICE_PORT_CAPTURE: &str = "lv1_storage_device_port_ids";

const fn call(thread: u8, sc: u64, id: u64) -> GameOsPortCall {
    GameOsPortCall { thread, sc, id }
}

/// The port id of each `construct_event_receive_port` call of the GameOS
/// kernel's boot, for each firmware that a source gives the ids for.
///
/// The partition's other objects decide each id, so no image read gives
/// it. On each hardware thread the 4.93 kernel makes these calls:
/// - one call in the setup of the thread's record;
/// - calls A, B and C in the thread's start;
/// - one call with the thread's record, after the calls of the start.
///
/// Thread 0 also makes these calls:
/// - one call in the create function of its boot logical SPE, after its
///   call C;
/// - one call for the network device's interrupt port;
/// - one call for the storage bus, then one for each of the five storage
///   devices.
///
/// The capture `lv2_event_port_ids`, [`RECORD_PORT_CAPTURE`],
/// [`super::spe::LOGICAL_SPE_OBJECT_CAPTURE`], [`NETWORK_PORT_CAPTURE`],
/// [`STORAGE_PORT_CAPTURE`] and [`STORAGE_DEVICE_PORT_CAPTURE`] read the
/// ids.
///
/// The rows key only the thread and the address. The rows of one thread
/// and address are in the order of the calls, so their ids ascend. The
/// hypervisor gives each call the lowest of those ids that is still
/// free. The rows of the storage `sc` are true
/// only while the storage bus function and the five storage device opens
/// make the calls there on thread 0. A later call there finds each id
/// held, and the hypervisor refuses it.
///
/// Facts: `docs/reference/facts/lv1/interrupt.md`, section
/// ``The 4.93 kernel's calls of `construct_event_receive_port` ``.
pub const GAME_OS_PORT_CALLS: &[GameOsPortCalls] = &[GameOsPortCalls {
    firmware: "4.93",
    calls: &[
        call(0, RECORD_SC, 3),
        call(1, RECORD_SC, 4),
        call(1, START_A_SC, 5),
        call(1, START_B_SC, 6),
        call(1, START_C_SC, 7),
        call(0, START_A_SC, 8),
        call(0, START_B_SC, 9),
        call(0, START_C_SC, 10),
        call(1, RECORD_START_SC, 12),
        call(0, SPE_SC, 16),
        call(0, RECORD_START_SC, 17),
        call(0, NETWORK_SC, 19),
        call(0, STORAGE_SC, 20),
        call(0, STORAGE_SC, 21),
        call(0, STORAGE_SC, 22),
        call(0, STORAGE_SC, 23),
        call(0, STORAGE_SC, 24),
        call(0, STORAGE_SC, 25),
    ],
}];

/// The kernel's calls at the firmware version `firmware`, or `None` when
/// no source gives their ids.
pub fn game_os_port_calls(firmware: &str) -> Option<&'static [GameOsPortCall]> {
    GAME_OS_PORT_CALLS
        .iter()
        .find(|calls| calls.firmware == firmware)
        .map(|calls| calls.calls)
}

/// The port id that lv1 gave the GameOS kernel's first call at the `sc`
/// address `sc` on the hardware thread `thread`.
///
/// The value is `None` when no source gives that id at the firmware
/// version `firmware`.
pub fn game_os_port_id(firmware: &str, thread: u8, sc: u64) -> Option<u64> {
    game_os_port_ids(firmware, thread, sc).next()
}

/// Each port id that lv1 gave the GameOS kernel's calls at the `sc`
/// address `sc` on the hardware thread `thread`, in the order of the
/// calls.
///
/// The iterator is empty when no source gives an id at the firmware
/// version `firmware`.
pub fn game_os_port_ids(firmware: &str, thread: u8, sc: u64) -> impl Iterator<Item = u64> {
    game_os_port_calls(firmware)
        .unwrap_or_default()
        .iter()
        .filter(move |call| call.thread == thread && call.sc == sc)
        .map(|call| call.id)
}

#[cfg(test)]
#[path = "tests/event_port_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/event_port_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/event_port_ids_console_tests.rs"]
mod ids_console_tests;

#[cfg(test)]
#[path = "tests/event_port_spe_console_tests.rs"]
mod spe_console_tests;

#[cfg(test)]
#[path = "tests/event_port_record_console_tests.rs"]
mod record_console_tests;

#[cfg(test)]
#[path = "tests/event_port_network_console_tests.rs"]
mod network_console_tests;

#[cfg(test)]
#[path = "tests/event_port_storage_console_tests.rs"]
mod storage_console_tests;

#[cfg(test)]
#[path = "tests/event_port_storage_device_console_tests.rs"]
mod storage_device_console_tests;

#[cfg(test)]
#[path = "tests/event_port_destruct_tests.rs"]
mod destruct_tests;
