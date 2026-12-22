//! The irq outlet of a device interrupt:
//! - the handler of `construct_io_irq_outlet` (hypercall 120);
//! - its interrupt id check and the r3 values of its failures;
//! - the outlet object that lv1 constructs and the id it returns;
//! - the kernel's call;
//! - the outlet id of each of the kernel's calls in its boot;
//! - the handler of `destruct_io_irq_outlet` (hypercall 121), its checks
//!   and what it does to the outlet.
//!
//! The facts come from the 4.93 `lv1.self` and `lv2_kernel.self`,
//! decrypted offline and read with `cellgov dev disasm`, and from the
//! console capture [`IO_IRQ_OUTLET_CAPTURE`]. The repository holds no
//! byte of either image, only these facts.
//!
//! # The handler
//!
//! The handler reads one input, r3, the interrupt id. It does these
//! steps:
//! 1. It refuses an interrupt id above [`IO_IRQ_INTERRUPT_ID_MAX`]; see
//!    [`IO_IRQ_OUTLET_ID_R3`].
//! 2. It allocates a 152-byte object, and constructs it as an outlet of
//!    the calling partition.
//! 3. It binds the outlet to the interrupt id in lv1's io irq table.
//! 4. It puts the outlet in the slot of the partition's object table
//!    that the outlet's id names.
//! 5. It returns 0, with the outlet's id in r4.
//!
//! r5 to r10 return 0, and a failed call returns 0 in r4 to r10 too.
//!
//! The handler returns `LV1_RESOURCE_SHORTAGE` (-2), zero-extended, in
//! these cases:
//! - lv1 cannot allocate the object;
//! - the constructor gives a nonzero status, for example when the
//!   object table holds no free id.
//!
//! # The outlet id
//!
//! The outlet takes the lowest free id of the partition's object table,
//! as an event receive port does; see [`super::event_port`]. The
//! partition's other objects decide that id, so no image read gives it.
//! The capture [`IO_IRQ_OUTLET_CAPTURE`] gives the ids of the kernel's
//! boot calls; see [`GAME_OS_IO_IRQ_OUTLETS`]. A new outlet has no
//! connection.
//!
//! # The bind
//!
//! The bind fails in these cases, and the handler then returns
//! [`IO_IRQ_OUTLET_BUSY_R3`]:
//! - the table's entry for the interrupt id holds an outlet with a
//!   reference;
//! - the table's doubleword at +1560 + 8 * id is not 0.
//!
//! lv1 keeps one table for the whole system, so an interrupt id that
//! another partition holds fails the bind too.
//!
//! # The kernel's call
//!
//! The kernel's port setup sends hypercall 120 for an interrupt object of
//! type 1, with the object's interrupt id in r3. For r3 = 0 it keeps r4
//! as the outlet.
//!
//! Linux `arch/powerpc/platforms/ps3/interrupt.c`, `ps3_io_irq_setup`,
//! makes the call with the interrupt id of a device, and connects the
//! outlet to a plug.
//!
//! # The destruct handler
//!
//! The handler reads one input, r3, the outlet id, and r4 to r10 return
//! 0. It returns [`IO_IRQ_OUTLET_DESTRUCT_NO_ENTRY_R3`] when one of these
//! checks fails:
//! 1. r3 is inside the range of the partition's object table, and
//!    lv1's id check passes for it.
//! 2. The table holds an object at r3.
//! 3. The object's class is the class of a port and of an outlet.
//! 4. The object's byte at +148 is not 0.
//! 5. The object's doubleword at +136 is the word that hypercall 120
//!    gives the outlet constructor.
//!
//! Only an outlet of `construct_io_irq_outlet` passes the checks. These
//! objects fail one:
//! - a port of `construct_event_receive_port`; see [`super::send_event`];
//! - a logical SPE, which holds another class; see [`super::send_event`];
//! - an address space;
//! - the irq outlet of the virtual UART;
//! - an irq outlet of a logical SPE.
//!
//! For an outlet that passes, the handler destroys the outlet and returns
//! 0. The destroy does these steps:
//! 1. It unbinds the interrupt id. It clears the interrupt's bit and
//!    mask in the io irq table, and writes the same word to the window
//!    of the BE's I/O interface 1. It then clears the table's entry for
//!    the interrupt id.
//! 2. For a connected outlet, it clears the plug's bit, as the
//!    disconnect step of `disconnect_irq_plug_ext` does (see
//!    [`super::irq_plug`]). It then removes the connection.
//! 3. It clears +148 and the outlet's slot of the partition's object
//!    table.
//!
//! No step of the destroy frees the outlet's id. So no image read gives
//! the time at which lv1 can give that id to a new object.
//!
//! # The kernel's destruct call
//!
//! The kernel's port teardown sends hypercall 121 for an interrupt object
//! of type 1, with r3 from the doubleword that its r4 points to.
//!
//! Facts: `hcall:construct_io_irq_outlet`, `topic:lv1.interrupt.construct_handler_s_steps`,
//! `topic:lv1.interrupt.outlet_constructor`, `topic:lv1.interrupt.bind_function`,
//! `topic:lv1.interrupt.4_93_kernel_s_call_of_construct_io_irq_outlet`,
//! `hcall:destruct_io_irq_outlet`, `topic:lv1.interrupt.destruct_handler_s_checks`,
//! `topic:lv1.interrupt.objects_that_fail_the_destruct_checks`,
//! `topic:lv1.interrupt.destroy_function_of_an_outlet`, `topic:lv1.interrupt.unbind_function`,
//! `topic:lv1.interrupt.window_of_the_io_irq_table`,
//! `topic:lv1.interrupt.4_93_kernel_s_call_of_destruct_io_irq_outlet`.

use crate::lv1::status::{zero_extended, LV1_BUSY, LV1_NO_ENTRY};

/// The handlers of hypercalls 120 and 121 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IoIrqOutletHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `construct_io_irq_outlet` handler.
    pub handler: u32,
    /// The address of the `destruct_io_irq_outlet` handler.
    pub destruct: u32,
}

/// Each firmware whose lv1 image shows the handlers, ascending.
///
/// The addresses are the entries of hypercalls 120 and 121 in the live
/// 4.93 hypercall table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const IO_IRQ_OUTLET_HANDLERS: &[IoIrqOutletHandler] = &[IoIrqOutletHandler {
    firmware: "4.93",
    handler: 0x2C0604,
    destruct: 0x2BFC70,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn io_irq_outlet_handler(firmware: &str) -> Option<&'static IoIrqOutletHandler> {
    IO_IRQ_OUTLET_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The largest interrupt id that the handler accepts. It compares the
/// whole doubleword of r3 with 63, unsigned
/// [OFW-4.93 lv1 a:0x2C06B0-0x2C06C0].
pub const IO_IRQ_INTERRUPT_ID_MAX: u64 = 63;

/// The r3 of `construct_io_irq_outlet` for an interrupt id above
/// [`IO_IRQ_INTERRUPT_ID_MAX`]: `LV1_NO_ENTRY` (-6), with r3 marked in
/// bit 32 [OFW-4.93 lv1 a:0x2C092C-0x2C093C].
///
/// The handler makes this check before any other, and before it changes
/// any state.
pub const IO_IRQ_OUTLET_ID_R3: u64 = (1 << 32) | zero_extended(LV1_NO_ENTRY);

/// The r3 of `construct_io_irq_outlet` for a failed bind:
/// `LV1_BUSY` (-9), with r3 marked in bit 32
/// [OFW-4.93 lv1 a:0x2C0770-0x2C0778] [OFW-4.93 lv1 a:0x2C0940-0x2C094C].
pub const IO_IRQ_OUTLET_BUSY_R3: u64 = (1 << 32) | zero_extended(LV1_BUSY);

/// The r3 of `destruct_io_irq_outlet` when r3 names no irq outlet that
/// `construct_io_irq_outlet` constructed: `LV1_NO_ENTRY` (-6), with r3
/// marked in bit 32 [OFW-4.93 lv1 a:0x2BFE1C-0x2BFE28].
///
/// The handler returns it for each failed check and changes no state.
pub const IO_IRQ_OUTLET_DESTRUCT_NO_ENTRY_R3: u64 = (1 << 32) | zero_extended(LV1_NO_ENTRY);

/// The `sc` of the kernel's port setup for an interrupt object of type 1
/// [OFW-4.93 lv2_kernel a:0x8000000000096438].
pub const PORT_SETUP_SC: u64 = 0x8000_0000_0009_6438;

/// The console capture of the irq outlet that lv1 binds to each device
/// interrupt, and of each outlet's id.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const IO_IRQ_OUTLET_CAPTURE: &str = "lv1_io_irq_outlet_ids";

/// One `construct_io_irq_outlet` call of the GameOS kernel's boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsIoIrqOutlet {
    /// The address of the call's `sc`.
    pub sc: u64,
    /// The interrupt id in r3.
    pub interrupt: u64,
    /// The outlet id that lv1 returned in r4.
    pub id: u64,
}

/// The kernel's calls at one firmware version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsIoIrqOutlets {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The calls, in ascending interrupt id.
    pub outlets: &'static [GameOsIoIrqOutlet],
    /// The id that lv1 gave the kernel's first port call. lv1 gives the
    /// lowest free id, so each lower id was held before that call. The
    /// kernel's boot address space holds one of them; see
    /// [`GAME_OS_BOOT_VAS_ID`](super::address_space::GAME_OS_BOOT_VAS_ID).
    pub first_object_id: u64,
    /// The ids below the first call's outlet id that objects hold on the
    /// console, where no source names the object. CellGov does not
    /// construct these objects, so it takes each id as held at every call.
    pub unnamed_held_ids: &'static [u64],
}

const fn outlet(interrupt: u64, id: u64) -> GameOsIoIrqOutlet {
    GameOsIoIrqOutlet {
        sc: PORT_SETUP_SC,
        interrupt,
        id,
    }
}

/// The outlet id of each `construct_io_irq_outlet` call of the GameOS
/// kernel's boot, for each firmware that a source gives the ids for.
///
/// The partition's other objects decide each id, so no image read gives
/// it. The capture [`IO_IRQ_OUTLET_CAPTURE`] reads the outlet that lv1
/// binds to each interrupt id, after boot to the XMB. Four interrupt ids
/// hold an outlet of the game OS partition, with the ids 28 to 31 in the
/// order of the interrupt ids. lv1 gives the lowest free id each time,
/// so the calls came in that order.
///
/// Each row is true only for the first call with its interrupt id. A
/// later call with the same interrupt id finds the outlet bound. Each row
/// is also true only while each lower object id is held.
///
/// At 4.93 these ids are held before the first call:
/// - ids 0 to 2, before the kernel's first port call, which lv1 gave
///   id 3; see
///   [`GAME_OS_PORT_CALLS`](super::event_port::GAME_OS_PORT_CALLS). The
///   kernel's boot address space holds id 2;
/// - the ids of the kernel's ports, its logical SPE, the SPE's outlets
///   and the virtual UART's outlet, which the hypervisor holds;
/// - ids 26 and 27. The outlet of the first call is 28, so objects held
///   both ids, but no capture or image read names them.
///
/// Facts: `topic:lv1.interrupt.port_id`, `topic:lv1.interrupt.outlet_constructor`.
pub const GAME_OS_IO_IRQ_OUTLETS: &[GameOsIoIrqOutlets] = &[GameOsIoIrqOutlets {
    firmware: "4.93",
    outlets: &[
        outlet(10, 28),
        outlet(11, 29),
        outlet(16, 30),
        outlet(47, 31),
    ],
    first_object_id: 3,
    unnamed_held_ids: &[26, 27],
}];

/// The outlet id that lv1 gave the GameOS kernel's call at the `sc`
/// address `sc` with the interrupt id `interrupt`.
///
/// The value is `None` when no source gives that id at the firmware
/// version `firmware`.
pub fn game_os_io_irq_outlet_id(firmware: &str, sc: u64, interrupt: u64) -> Option<u64> {
    GAME_OS_IO_IRQ_OUTLETS
        .iter()
        .find(|calls| calls.firmware == firmware)?
        .outlets
        .iter()
        .find(|call| call.sc == sc && call.interrupt == interrupt)
        .map(|call| call.id)
}

#[cfg(test)]
#[path = "tests/io_irq_outlet_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/io_irq_outlet_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/io_irq_outlet_destruct_tests.rs"]
mod destruct_tests;
