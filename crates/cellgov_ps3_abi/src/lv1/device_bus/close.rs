//! The facts of `close_device`.
//!
//! The close function runs the access check that
//! `docs/reference/facts/lv1/network.md`, section `The access check`,
//! describes. The check runs before each step that changes state. A close
//! of a device that the caller does not hold open changes nothing.
//!
//! For devices 0, 1 and 2 of bus 1, the close entry of device 0 does the
//! close. It removes the caller's DMA mappings, frees the caller's DMA
//! regions and removes the caller's MMIO mappings. After the close, the
//! device's DMA pool is in its state before the partition's first
//! allocate, and the next allocates give the same addresses again. The
//! close of device 0 also tears down the network device, as
//! `docs/reference/facts/lv1/network.md`, section
//! `The teardown and the reopen`, describes.
//!
//! The close of the storage bus reads the state of the storage devices.
//!
//! Facts: `docs/reference/facts/lv1/device_bus.md`, sections
//! `close_device`, `The close function`, `The close of bus 1 device 0`,
//! `The close hook of the network device`,
//! `The teardown steps of the network device`,
//! `The close entry of bus 1 device 0`,
//! `The DMA unmap step of the close entry`,
//! `The DMA free step of the close entry`,
//! `The bus address release of the close entry`,
//! `The segment give-back of the close entry`, `The segment owner`,
//! `The owner's event 3`, `The close of bus 1 devices 1 and 2` and
//! `The close of the storage bus`.

use super::open::OPEN_DEVICE_BUS_MAX;
use super::storage_bus::storage_bus_device_absent;
use crate::lv1::status::{zero_extended, LV1_WRONG_STATE};

/// The handler of hypercall 171 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CloseDeviceHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `close_device` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 171 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const CLOSE_DEVICE_HANDLERS: &[CloseDeviceHandler] = &[CloseDeviceHandler {
    firmware: "4.93",
    handler: 0x306EEC,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn close_device_handler(firmware: &str) -> Option<&'static CloseDeviceHandler> {
    CLOSE_DEVICE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `close_device` for a bus id above [`OPEN_DEVICE_BUS_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3 marked in the high word
/// [OFW-4.93 lv1 a:0x30701C-0x30702C].
pub const CLOSE_DEVICE_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 of `close_device` for bus id 0: `LV1_NO_ENTRY` (-6), with r3
/// marked in the high word [OFW-4.93 lv1 a:0x236420-0x236428]
/// [OFW-4.93 lv1 a:0x237520-0x237540].
pub const CLOSE_DEVICE_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `close_device` when the access check finds no device:
/// `LV1_NO_ENTRY` (-6), with r4 marked in the high word
/// [OFW-4.93 lv1 a:0x236464-0x236474] [OFW-4.93 lv1 a:0x237520-0x237540].
pub const CLOSE_DEVICE_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 of `close_device` for a device that the caller does not hold
/// open: `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x236534-0x236538] [OFW-4.93 lv1 a:0x237520-0x23752C].
pub const CLOSE_DEVICE_NOT_OPEN_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The r3 of `close_device`'s checks that read no state, for device
/// `device` of bus `bus`, or `None` when the call passes them.
///
/// The checks run in this order:
/// 1. a bus id above [`OPEN_DEVICE_BUS_MAX`] gets
///    [`CLOSE_DEVICE_BUS_RANGE_R3`];
/// 2. bus id 0 gets [`CLOSE_DEVICE_NO_BUS_R3`];
/// 3. a device of bus [`STORAGE_BUS`] that
///    [`storage_bus_device_absent`] names gets
///    [`CLOSE_DEVICE_NO_DEVICE_R3`]. The access check finds no device for
///    it [OFW-4.93 lv1 a:0x2364E8-0x2364F4]
///    [OFW-4.93 lv1 a:0x236554-0x236558].
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `close_device` and `The close function`.
///
/// [`STORAGE_BUS`]: super::STORAGE_BUS
pub const fn close_device_check_r3(bus: u64, device: u64) -> Option<u64> {
    if bus > OPEN_DEVICE_BUS_MAX {
        Some(CLOSE_DEVICE_BUS_RANGE_R3)
    } else if bus == 0 {
        Some(CLOSE_DEVICE_NO_BUS_R3)
    } else if storage_bus_device_absent(bus, device) {
        Some(CLOSE_DEVICE_NO_DEVICE_R3)
    } else {
        None
    }
}
