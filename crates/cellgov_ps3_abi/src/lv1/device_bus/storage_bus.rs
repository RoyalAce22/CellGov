//! The facts of `open_device` for the storage bus and its devices.
//!
//! The open of the storage bus or of a storage device is lv1's partition
//! check, which takes one of two open slots of the object. After the 4.93
//! boot, the game OS partition holds a slot of the storage bus with
//! r5 = 0, and a slot of each storage device with r5 =
//! 0x8000000000000000. No free slot comes before that slot, so a second
//! open by the game OS partition gets -9.
//!
//! CellGov keeps only the device id and the r5 of each game OS open. It
//! does not model these parts of the object:
//! - the slot of partition 1;
//! - the partition at +112 and the byte at +108;
//! - the storage bus's record and its entries.
//!
//! Facts: `docs/reference/facts/lv1/device_bus.md`, sections
//! `The storage bus lookup`, `The storage bus object`,
//! `The storage bus open method`, `The storage partition check`,
//! `The 4.93 kernel's open of the storage bus`,
//! `The open of a storage device` and
//! `The 4.93 kernel's open of a storage device`.

use crate::lv1::status::{zero_extended, LV1_BUSY};
use crate::lv1::storage::STORAGE_DEVICE_ID_MAX;
use crate::lv1::storage_registration::registration;

/// The bus id of the storage bus, which the lookup reads from the storage
/// bus object [OFW-4.93 lv1 a:0x2365B0-0x2365B4].
pub const STORAGE_BUS: u64 = 4;

/// The device id that names the storage bus object itself, -1
/// [OFW-4.93 lv1 a:0x2365F0-0x2365FC].
pub const STORAGE_BUS_DEVICE: u64 = u64::MAX;

/// Whether `open_device` of device `device` on bus `bus` opens the storage
/// bus object.
pub const fn opens_storage_bus(bus: u64, device: u64) -> bool {
    bus == STORAGE_BUS && device == STORAGE_BUS_DEVICE
}

/// Whether the lookup finds no device for device `device` of bus `bus`
/// whatever the storage bus object holds.
///
/// For bus [`STORAGE_BUS`], this holds for a device id above
/// [`STORAGE_DEVICE_ID_MAX`] other than [`STORAGE_BUS_DEVICE`]. The open
/// of such a device returns [`OPEN_DEVICE_NO_DEVICE_R3`].
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The storage bus lookup`.
///
/// [`OPEN_DEVICE_NO_DEVICE_R3`]: super::OPEN_DEVICE_NO_DEVICE_R3
pub const fn storage_bus_device_absent(bus: u64, device: u64) -> bool {
    bus == STORAGE_BUS && device > STORAGE_DEVICE_ID_MAX && device != STORAGE_BUS_DEVICE
}

/// The r3 of an open of the storage bus that the partition holds open:
/// `LV1_BUSY` (-9), zero-extended.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `The storage partition check`, `The storage bus open method` and
/// `The storage bus lookup`.
pub const OPEN_STORAGE_BUS_BUSY_R3: u64 = zero_extended(LV1_BUSY);

/// The read-only lv1 capture of the storage bus object after the 4.93
/// boot, which shows the game OS partition's open of the storage bus.
/// The value is the capture's ID in the microtest suite.
pub const STORAGE_BUS_OPEN_CAPTURE: &str = "lv1_storage_bus_open";

/// The read-only lv1 capture of the storage device objects after the 4.93
/// boot, which shows the game OS partition's open of each device.
/// The value is the capture's ID in the microtest suite.
pub const STORAGE_DEVICE_OPEN_CAPTURE: &str = "lv1_storage_device_open";

/// Whether `open_device` of device `device` on bus `bus` at the firmware
/// version `firmware` opens a storage device whose open path CellGov read.
///
/// The read covers each device of the bus table of [`registration`] at
/// `firmware`. [`STORAGE_DEVICE_OPEN_CAPTURE`] reads the device object of
/// each 4.93 device.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The open of a storage device`.
pub fn opens_storage_device(firmware: &str, bus: u64, device: u64) -> bool {
    bus == STORAGE_BUS
        && device <= STORAGE_DEVICE_ID_MAX
        && registration(firmware).is_some_and(|table| table.device(device).is_some())
}

/// The r3 of an open of a storage device that the partition holds open:
/// `LV1_BUSY` (-9), zero-extended.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `The storage partition check` and `The storage bus lookup`.
pub const OPEN_STORAGE_DEVICE_BUSY_R3: u64 = zero_extended(LV1_BUSY);

#[cfg(test)]
#[path = "tests/absent_device_tests.rs"]
mod absent_device_tests;
