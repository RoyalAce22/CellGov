//! The facts of `open_device`: the handler, the open function and devices
//! 0 to 2 of bus 1.
//!
//! For devices 0, 1 and 2 of bus 1, the open entry of device 0 keeps the
//! caller's partition and sets the device's open flag. No step reads r5.
//! Devices 1 and 2 open through a controller, whose open cannot give -5
//! after the open entry succeeds. For device 0, the open hook fails only
//! on state of lv1's own, and no input of the call selects a failure.
//!
//! Facts: `hcall:open_device`, `topic:lv1.device_bus.open_function`,
//! `topic:lv1.device_bus.open_of_bus_1_device_0`,
//! `topic:lv1.device_bus.open_hook_of_bus_1_device_0`,
//! `topic:lv1.device_bus.open_of_bus_1_device_1`, `topic:lv1.device_bus.open_of_bus_1_device_2`.

use crate::lv1::status::{zero_extended, LV1_BUSY};

/// The handler of hypercall 170 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenDeviceHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `open_device` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 170 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const OPEN_DEVICE_HANDLERS: &[OpenDeviceHandler] = &[OpenDeviceHandler {
    firmware: "4.93",
    handler: 0x305A38,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn open_device_handler(firmware: &str) -> Option<&'static OpenDeviceHandler> {
    OPEN_DEVICE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The largest bus id that the handler gives the open function.
pub const OPEN_DEVICE_BUS_MAX: u64 = 4;

/// The r3 of `open_device` for a bus id above [`OPEN_DEVICE_BUS_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3 marked in the high word
/// [OFW-4.93 lv1 a:0x305B78-0x305B84].
pub const OPEN_DEVICE_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 of `open_device` for bus id 0: `LV1_NO_ENTRY` (-6), with r3
/// marked in the high word [OFW-4.93 lv1 a:0x237724-0x237750].
pub const OPEN_DEVICE_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 of `open_device` when the lookup finds no device:
/// `LV1_NO_ENTRY` (-6), with r4 marked in the high word
/// [OFW-4.93 lv1 a:0x237780-0x23778C].
pub const OPEN_DEVICE_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 of `open_device` for a device that is open: `LV1_BUSY` (-9),
/// zero-extended.
///
/// The device's open entry returns -9 [OFW-4.93 lv1 a:0x2280A4]. The open
/// function clears the high word on the path of each of the devices 0, 1
/// and 2 of bus 1.
///
/// Facts: `topic:lv1.device_bus.busy_answer_of_the_open_function`.
pub const OPEN_DEVICE_BUSY_R3: u64 = zero_extended(LV1_BUSY);

/// The bus of the devices whose open path CellGov read.
pub const OPEN_DEVICE_READ_BUS: u64 = 1;

/// The device ids, on [`OPEN_DEVICE_READ_BUS`], whose open path CellGov
/// read, ascending.
pub const OPEN_DEVICE_READ_DEVICES: &[u64] = &[0, 1, 2];

/// Whether CellGov read lv1's open path for device `device` of bus `bus`.
pub fn open_device_path_read(bus: u64, device: u64) -> bool {
    bus == OPEN_DEVICE_READ_BUS && OPEN_DEVICE_READ_DEVICES.contains(&device)
}

/// The r3 of the handler's bus checks for the bus id `bus`, or `None`
/// when `bus` passes them:
/// - a bus id above [`OPEN_DEVICE_BUS_MAX`] gets
///   [`OPEN_DEVICE_BUS_RANGE_R3`];
/// - bus id 0 gets [`OPEN_DEVICE_NO_BUS_R3`].
pub const fn open_device_bus_r3(bus: u64) -> Option<u64> {
    if bus > OPEN_DEVICE_BUS_MAX {
        Some(OPEN_DEVICE_BUS_RANGE_R3)
    } else if bus == 0 {
        Some(OPEN_DEVICE_NO_BUS_R3)
    } else {
        None
    }
}
