//! The event receive port of a partition:
//! - the handler of `construct_event_receive_port` (hypercall 18);
//! - the port object that lv1 constructs and the id it returns;
//! - the port fields that later interrupt calls read;
//! - the port id of each call of the GameOS kernel's boot.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! The handler [OFW-4.93 lv1 a:0x2EF424] reads no input register. It
//! gives the function [OFW-4.93 lv1 a:0x2E24E8] the address of the
//! return slot of r4, HSPRG0 - 0x6A38 [OFW-4.93 lv1 a:0x2EF4A0-0x2EF4AC],
//! and returns the r3 of that function [OFW-4.93 lv1 a:0x2EF518]. The
//! function does these steps:
//! 1. It allocates a 168-byte object [OFW-4.93 lv1 a:0x2E250C-0x2E2530].
//! 2. It constructs the object as a port with the calling partition
//!    [OFW-4.93 lv1 a:0x2E2540]. See the list of port fields below.
//! 3. It puts the port in the slot of the partition's object table that
//!    the port id names [OFW-4.93 lv1 a:0x2E2610-0x2E2618].
//! 4. It stores the port id in the return slot of r4, and returns 0
//!    [OFW-4.93 lv1 a:0x2E2628-0x2E2634].
//!
//! The handler writes no other return slot, and the vector's entry
//! zeroes the slots [OFW-4.93 lv1 a:0x0C08]. So r5 to r10 return 0.
//!
//! The function returns `LV1_RESOURCE_SHORTAGE` (-2), zero-extended, in
//! these cases [OFW-4.93 lv1 a:0x2E2668-0x2E2684]:
//! - lv1 cannot allocate the object;
//! - the constructor returns a nonzero status, for example when the
//!   object table holds no free id.
//!
//! The port id is the port's id in the partition's object table. The
//! port constructor [OFW-4.93 lv1 a:0x2DF60C] calls the object
//! constructor [OFW-4.93 lv1 a:0x2CC64C] with the partition
//! [OFW-4.93 lv1 a:0x2DF644]. The object constructor gives the table's
//! allocator [OFW-4.93 lv1 a:0x2CA258] the address of +72
//! [OFW-4.93 lv1 a:0x2CC6DC-0x2CC6EC]. The allocator takes the first free
//! id of the table [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C]. The logical PPE
//! and the virtual address spaces take their ids from the same table;
//! see [`super::ppe`] and [`super::address_space`].
//!
//! The port constructor sets these port fields:
//! - +120 holds the partition [OFW-4.93 lv1 a:0x2DF670].
//! - +128 holds the port's connection, 0 for no connection
//!   [OFW-4.93 lv1 a:0x2DF688].
//! - +144 holds the bit number of the connected plug, 0 at first
//!   [OFW-4.93 lv1 a:0x2DF678].
//! - +148 is 1 when the object constructor succeeded
//!   [OFW-4.93 lv1 a:0x2DF668-0x2DF694].
//! - +149 is the pending byte, 0 at first [OFW-4.93 lv1 a:0x2DF67C].
//!
//! Later interrupt calls read the port by its id:
//! - `connect_irq_plug_ext` (hypercall 12) looks up its r6 in the object
//!   table and checks the object's class word at +48. A failed lookup
//!   returns `LV1_NO_ENTRY` (-6) with r6 marked
//!   [OFW-4.93 lv1 a:0x2EA16C-0x2EA1A8]. Its connect step sets +128 and
//!   +144; see [`super::irq_plug`].
//! - `send_event_locally` (hypercall 24) gives its r3 to the function
//!   [OFW-4.93 lv1 a:0x2E269C] [OFW-4.93 lv1 a:0x2EF5B4]. That function
//!   looks up r3 the same way, and also checks the word at +136
//!   [OFW-4.93 lv1 a:0x2E27CC-0x2E27F8].
//! - The event function [OFW-4.93 lv1 a:0x2DF808] needs +148 set, and
//!   sets the pending byte [OFW-4.93 lv1 a:0x2DF850-0x2DF87C]. For a
//!   port with a connection, it gives the bit number at +144 to the
//!   function [OFW-4.93 lv1 a:0x2C65B8] [OFW-4.93 lv1 a:0x2DF8BC-0x2DF8C8],
//!   which sets the bit in the thread's interrupt status; see
//!   [`super::interrupt`].
//!
//! # `destruct_event_receive_port`
//!
//! The handler of hypercall 19 [OFW-4.93 lv1 a:0x2EF31C] gives r3 to the
//! function [OFW-4.93 lv1 a:0x2E214C] [OFW-4.93 lv1 a:0x2EF39C-0x2EF3A0]
//! and returns the r3 of that function. It writes no return slot, and
//! the vector's entry zeroes the slots [OFW-4.93 lv1 a:0x0C08]. So r4 to
//! r10 return 0.
//!
//! The function looks up r3 in the partition's object table
//! [OFW-4.93 lv1 a:0x2E2174-0x2E2274]. It returns
//! [`EVENT_PORT_DESTRUCT_NO_ENTRY_R3`] when one of these checks fails
//! [OFW-4.93 lv1 a:0x2E22A0-0x2E22AC]:
//! - The table holds an object at r3. An id past the table's last id
//!   [OFW-4.93 lv1 a:0x2E21AC-0x2E21BC], a free id
//!   [OFW-4.93 lv1 a:0x2E21C0-0x2E21D4] and a cleared slot
//!   [OFW-4.93 lv1 a:0x2E2274-0x2E227C] fail.
//! - The object's class word at +48 is the class in the TOC slot at
//!   r2 - 7888 [OFW-4.93 lv1 a:0x2E2280-0x2E228C], as for
//!   `send_event_locally`; see [`super::send_event`].
//! - The object's doubleword at +136 is the word in the TOC slot at
//!   r2 - 7896 [OFW-4.93 lv1 a:0x2E2290-0x2E229C]. That slot holds
//!   0x3298D2 [OFW-4.93 lv1 a:0x358164]. The irq outlets hold other words:
//!   0x3298C4 for a device interrupt [OFW-4.93 lv1 a:0x357714], 0x329918
//!   for the virtual UART [OFW-4.93 lv1 a:0x3588AC], and 0 or 0x351420
//!   for a logical SPE [OFW-4.93 lv1 a:0x359E54]; see
//!   [`super::io_irq_outlet`].
//! - The port's byte at +148 is not 0. The function reads the byte under
//!   the port's lock at +88 [OFW-4.93 lv1 a:0x2E2324-0x2E2388].
//!
//! The function then calls the destroy function [OFW-4.93 lv1 a:0x2DFECC]
//! [OFW-4.93 lv1 a:0x2E2394-0x2E2398], which destroys an irq outlet of
//! hypercall 120 too; see [`super::io_irq_outlet`] for its steps. For a
//! port, these steps apply:
//! 1. The destroy function calls a method of each entry of the list at
//!    +112 [OFW-4.93 lv1 a:0x2DFF3C-0x2DFF90].
//! 2. For a port with a connection at +128, it clears the plug's bit, as
//!    `disconnect_irq_plug_ext` does, and stores 0 in the plug's slot and
//!    at +128 [OFW-4.93 lv1 a:0x2DFF94-0x2E001C].
//! 3. It clears +148 and the slot of the object table that the id names,
//!    and it releases the table's reference to the port
//!    [OFW-4.93 lv1 a:0x2E003C-0x2E00F0].
//!
//! A status other than 0 from the destroy function gives
//! [`EVENT_PORT_DESTRUCT_NO_ENTRY_R3`] for 0x96095A03, and 0xFFFF8000
//! otherwise [OFW-4.93 lv1 a:0x2E239C-0x2E23C0]. The destroy function
//! returns 0x96095A03 only for a byte at +148 that is 0, which the lookup
//! has already checked. The lookup releases the lock at +88 before the
//! call [OFW-4.93 lv1 a:0x2E236C-0x2E2380], and the destroy function reads
//! the byte again [OFW-4.93 lv1 a:0x2DFF28-0x2DFF38]. So a destruct of the
//! same port on the other hardware thread in that window gets the no-entry
//! status.
//!
//! After the destroy function, the function walks the list at +152
//! [OFW-4.93 lv1 a:0x2E23E0-0x2E24E4]. It unlinks and releases each
//! entry whose link at +48 has its low bit set, and calls no method of
//! that entry
//! [OFW-4.93 lv1 a:0x2E2404-0x2E2448] [OFW-4.93 lv1 a:0x2E249C-0x2E24D8].
//! It calls a method of each other entry with the port
//! [OFW-4.93 lv1 a:0x2E2454-0x2E2478].
//! It then returns 0 [OFW-4.93 lv1 a:0x2E2440]. The function of
//! `construct_event_receive_port` stores 0 at +152, so the list is empty
//! at first [OFW-4.93 lv1 a:0x2E2508] [OFW-4.93 lv1 a:0x2E2548].
//!
//! No step walks the list at +104. `connect_interrupt_event_receive_port`
//! puts its entry on that list [OFW-4.93 lv1 a:0x2462D0-0x2462E8], and
//! its disconnect removes the entry [OFW-4.93 lv1 a:0x2457EC-0x245820];
//! see `docs/reference/facts/lv1/network.md`, sections
//! `The port connect function` and `The port disconnect function`. So
//! the destroy leaves that connection in place. The connection's link
//! function keeps the port without a reference
//! [OFW-4.93 lv1 a:0x2BED8C-0x2BEDF4]. Later connect and
//! disconnect calls on that connection test bits 2 to 31 of the word at
//! +8 of the port [OFW-4.93 lv1 a:0x245FA0-0x245FB0]
//! [OFW-4.93 lv1 a:0x2457BC-0x2457C8], which count its references
//! [OFW-4.93 lv1 a:0x2BED58-0x2BED6C]. So their answers depend on each
//! reference that lv1 holds to the port.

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
/// The capture `lv2_event_port_ids` reads the id of each of these calls.
/// Its README cites the place where the kernel stores each id.
///
/// Thread 0 runs the kernel's subsystem init before its call A
/// [OFW-4.93 lv2_kernel a:0x80000000002656bc]
/// [OFW-4.93 lv2_kernel a:0x80000000002657a8-0x80000000002657ac]. In the
/// capture, thread 1's start calls took their ids before thread 0's.
///
/// Only thread 0 calls the kernel's setup of its boot logical SPE, after
/// its call C [OFW-4.93 lv2_kernel a:0x80000000002658d8]
/// [OFW-4.93 lv2_kernel a:0x8000000000265960]. So thread 0 makes the one
/// call in the create function of that SPE, after its calls of
/// `get_spe_irq_outlet`. The capture
/// [`super::spe::LOGICAL_SPE_OBJECT_CAPTURE`] reads that id at +88 of the
/// SPE object, where the kernel stores it
/// [OFW-4.93 lv2_kernel a:0x800000000004f21c-0x800000000004f224].
///
/// Each thread's start then gives the thread's record to a function that
/// makes one more call [OFW-4.93 lv2_kernel a:0x8000000000265920-0x8000000000265928].
/// Thread 0 makes that call after the setup of its boot logical SPE
/// [OFW-4.93 lv2_kernel a:0x80000000002659c0]. The capture
/// [`RECORD_PORT_CAPTURE`] reads its id at +0x38 of each record, where
/// the kernel stores it [OFW-4.93 lv2_kernel a:0x8000000000027d44].
///
/// The network driver's `net_set_interrupt_status_indicator` success path
/// calls the function that makes the device's interrupt port
/// [OFW-4.93 lv2_kernel a:0x80000000000a3548]. That function gives the
/// port id to `connect_interrupt_event_receive_port` (hypercall 197)
/// [OFW-4.93 lv2_kernel a:0x80000000000a291c-0x80000000000a2930]. lv1
/// keeps the port that it connects to the network device's interrupt. The
/// capture [`NETWORK_PORT_CAPTURE`] reads that port's id in lv1.
///
/// After the storage bus open, the storage bus function registers an
/// interrupt object of type 2 for the storage bus
/// [OFW-4.93 lv2_kernel a:0x80000000000ae140-0x80000000000ae170]. The
/// kernel's port setup sends hypercall 18 for that object, then gives the
/// port id to hypercall 197
/// [OFW-4.93 lv2_kernel a:0x8000000000096490-0x80000000000964cc]. The
/// capture [`STORAGE_PORT_CAPTURE`] reads the port that lv1 connects to
/// the storage bus, and its id. The id is the lowest free id
/// [OFW-4.93 lv1 a:0x2CA258], the id after the network device's port.
///
/// The port setup serves each interrupt object of type 2. Two other
/// kernel functions register an interrupt object through it:
/// - one sets up type 2 for a device it opens
///   [OFW-4.93 lv2_kernel a:0x80000000000ac158-0x80000000000ac164]
///   [OFW-4.93 lv2_kernel a:0x80000000000ac1ec];
/// - one passes its caller's type
///   [OFW-4.93 lv2_kernel a:0x8000000000094580-0x80000000000945bc].
///
/// The first of the two is the kernel's device object. It registers its
/// object only after `open_device` of its device returns 0
/// [OFW-4.93 lv2_kernel a:0x80000000000ac120-0x80000000000ac12c]. So the
/// open of each storage device reaches the port setup after the storage
/// bus function. The capture [`STORAGE_DEVICE_PORT_CAPTURE`] reads the
/// port that lv1 connects to each of the five storage devices: devices 0
/// to 4 hold the ids 21 to 25. lv1 gives the lowest free id each time
/// [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C], so the ids are in the order of the
/// calls.
///
/// The rows key only the thread and the address. The rows of one thread
/// and address are in the order of the calls, so their ids ascend. The
/// hypervisor gives each call the lowest of those ids that is still
/// free. The rows of the storage `sc` are true
/// only while the storage bus function and the five storage device opens
/// make the calls there on thread 0. A later call there finds each id
/// held, and the hypervisor refuses it.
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
