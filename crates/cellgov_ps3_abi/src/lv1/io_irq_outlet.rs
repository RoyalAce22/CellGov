//! The irq outlet of a device interrupt:
//! - the handler of `construct_io_irq_outlet` (hypercall 120);
//! - its interrupt id check and the r3 values of its failures;
//! - the outlet object that lv1 constructs and the id it returns;
//! - the kernel's call;
//! - the outlet id of each of the kernel's calls in its boot.
//!
//! The facts come from the 4.93 `lv1.self` and `lv2_kernel.self`,
//! decrypted offline and read with `cellgov dev disasm`, and from the
//! console capture [`IO_IRQ_OUTLET_CAPTURE`]. The repository holds no
//! byte of either image, only these facts.
//!
//! # The handler
//!
//! The handler [OFW-4.93 lv1 a:0x2C0604] reads one input, r3, the
//! interrupt id [OFW-4.93 lv1 a:0x2C0618]. It returns the r3 that it
//! builds in r31 [OFW-4.93 lv1 a:0x2C08C4]. It does these steps:
//! 1. It refuses an interrupt id above [`IO_IRQ_INTERRUPT_ID_MAX`]
//!    [OFW-4.93 lv1 a:0x2C06B0-0x2C06C0]; see [`IO_IRQ_OUTLET_ID_R3`].
//! 2. It allocates a 152-byte object [OFW-4.93 lv1 a:0x2C06C8-0x2C06E4].
//! 3. It constructs the object as an outlet of the calling partition
//!    [OFW-4.93 lv1 a:0x2C06F4].
//! 4. It binds the outlet to the interrupt id in a table that lv1 loads
//!    from its TOC [OFW-4.93 lv1 a:0x2C06AC-0x2C06B8]
//!    [OFW-4.93 lv1 a:0x2C0760-0x2C0778].
//! 5. It puts the outlet in the slot of the partition's object table
//!    that the outlet's id names [OFW-4.93 lv1 a:0x2C077C-0x2C083C].
//! 6. It stores the outlet's id, the doubleword at +72, in the return
//!    slot of r4, HSPRG0 - 0x6A38, and returns 0
//!    [OFW-4.93 lv1 a:0x2C084C-0x2C085C].
//!
//! The handler writes no other return slot, and the vector's entry
//! zeroes the slots [OFW-4.93 lv1 a:0x0C08]. So r5 to r10 return 0, and
//! a failed call returns 0 in r4 to r10 too.
//!
//! The handler returns `LV1_RESOURCE_SHORTAGE` (-2), zero-extended, in
//! these cases [OFW-4.93 lv1 a:0x2C0914-0x2C091C]:
//! - lv1 cannot allocate the object [OFW-4.93 lv1 a:0x2C06E4];
//! - the constructor gives a nonzero status, for example when the
//!   object table holds no free id [OFW-4.93 lv1 a:0x2C06F8-0x2C0700].
//!
//! # The outlet id
//!
//! The outlet constructor [OFW-4.93 lv1 a:0x2DF6B8] calls the object
//! constructor [OFW-4.93 lv1 a:0x2CC64C] [OFW-4.93 lv1 a:0x2DF6F0], as the
//! event receive port constructor does; see [`super::event_port`]. So
//! the outlet takes the lowest free id of the partition's object table,
//! and the partition's other objects decide that id. No image read gives
//! it. The capture [`IO_IRQ_OUTLET_CAPTURE`] gives the ids of the kernel's
//! boot calls; see [`GAME_OS_IO_IRQ_OUTLETS`].
//!
//! The outlet constructor leaves +128 at 0, for no connection
//! [OFW-4.93 lv1 a:0x2DF734], as the port constructor does.
//!
//! # The bind
//!
//! The bind function [OFW-4.93 lv1 a:0x2C0394] returns a nonzero status
//! [OFW-4.93 lv1 a:0x2C05F4-0x2C05FC] in these cases:
//! - the table's entry at +40 + 24 * id holds an object whose word at +8,
//!   shifted right by 2, is not 0 [OFW-4.93 lv1 a:0x2C03F8-0x2C0424];
//! - the table's doubleword at +1560 + 8 * id is not 0
//!   [OFW-4.93 lv1 a:0x2C0428-0x2C0438].
//!
//! The handler then returns [`IO_IRQ_OUTLET_BUSY_R3`]. lv1 keeps one
//! table for the whole system, so an interrupt id that another partition
//! holds fails the bind too.
//!
//! # The kernel's call
//!
//! The kernel's port setup sends hypercall 120 for an interrupt object of
//! type 1 [OFW-4.93 lv2_kernel a:0x8000000000096428-0x800000000009642C],
//! with r3 from +24 of the object
//! [OFW-4.93 lv2_kernel a:0x8000000000096430-0x8000000000096438]. For
//! r3 = 0 it keeps r4 as the outlet
//! [OFW-4.93 lv2_kernel a:0x8000000000096444]
//! [OFW-4.93 lv2_kernel a:0x8000000000096488]. The initializer of an
//! interrupt object stores the type at +16 and the interrupt id at +24
//! [OFW-4.93 lv2_kernel a:0x8000000000096340-0x8000000000096344]. One
//! kernel function gives it type 1 and its own r6 as the interrupt id
//! [OFW-4.93 lv2_kernel a:0x800000000009468C-0x8000000000094690].
//!
//! Linux `arch/powerpc/platforms/ps3/interrupt.c`, `ps3_io_irq_setup`,
//! makes the call with the interrupt id of a device, and connects the
//! outlet to a plug.

use crate::lv1::status::{zero_extended, LV1_BUSY, LV1_NO_ENTRY};

/// The handler of hypercall 120 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IoIrqOutletHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `construct_io_irq_outlet` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 120 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]).
pub const IO_IRQ_OUTLET_HANDLERS: &[IoIrqOutletHandler] = &[IoIrqOutletHandler {
    firmware: "4.93",
    handler: 0x2C0604,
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

/// The `sc` of the kernel's port setup for an interrupt object of type 1
/// [OFW-4.93 lv2_kernel a:0x8000000000096438].
pub const PORT_SETUP_SC: u64 = 0x8000_0000_0009_6438;

/// The console capture of the irq outlet that lv1 binds to each device
/// interrupt, and of each outlet's id.
///
/// The path is relative to the workspace root. Its README gives the
/// method and the analysis.
pub const IO_IRQ_OUTLET_CAPTURE: &str = "tests/micro/lv1_io_irq_outlet_ids";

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
/// order of the interrupt ids. lv1 gives the lowest free id each time
/// [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C], so the calls came in that order.
///
/// Each row is true only for the first call with its interrupt id. A
/// later call with the same interrupt id finds the outlet bound. Each row
/// is also true only while each lower object id is held, because lv1
/// gives a call the lowest free id.
///
/// At 4.93 these ids are held before the first call:
/// - ids 0 to 2, before the kernel's first port call, which lv1 gave
///   id 3; see
///   [`GAME_OS_PORT_CALLS`](super::event_port::GAME_OS_PORT_CALLS). The
///   kernel's boot address space takes its id from the same table
///   [OFW-4.93 lv1 a:0x2CC6EC] and holds id 2;
/// - the ids of the kernel's ports, its logical SPE, the SPE's outlets
///   and the virtual UART's outlet, which the hypervisor holds;
/// - ids 26 and 27. The outlet of the first call is 28, so objects held
///   both ids, but no capture or image read names them.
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
