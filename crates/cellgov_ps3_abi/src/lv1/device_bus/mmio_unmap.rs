//! The facts of `unmap_device_mmio_region`: the handler and its checks.
//!
//! The call returns 0 in r4 to r10. It removes the first mapping of the
//! caller, in slot order, whose range holds the address in r5.
//!
//! Facts: `hcall:unmap_device_mmio_region`, `topic:lv1.device_bus.mmio_unmap_function`,
//! `topic:lv1.device_bus.device_s_mmio_unmap_function`,
//! `topic:lv1.device_bus.mmio_mapping_find_function`, `topic:lv1.device_bus.mmio_free`.

use crate::lv1::status::{zero_extended, LV1_WRONG_STATE};

/// The handler of hypercall 173 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MmioUnmapHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `unmap_device_mmio_region` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 173 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const MMIO_UNMAP_HANDLERS: &[MmioUnmapHandler] = &[MmioUnmapHandler {
    firmware: "4.93",
    handler: 0x306C10,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn mmio_unmap_handler(firmware: &str) -> Option<&'static MmioUnmapHandler> {
    MMIO_UNMAP_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `unmap_device_mmio_region` for a bus id above
/// [`OPEN_DEVICE_BUS_MAX`]: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3
/// marked in the high word [OFW-4.93 lv1 a:0x306D50-0x306D5C].
///
/// The high-word bits mark the inputs:
/// - bit 32 marks r3;
/// - bit 33 marks r4;
/// - bit 34 marks r5.
///
/// [`OPEN_DEVICE_BUS_MAX`]: super::OPEN_DEVICE_BUS_MAX
pub const MMIO_UNMAP_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 for bus id 0: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x236420-0x236428] [OFW-4.93 lv1 a:0x2371F0-0x23720C].
pub const MMIO_UNMAP_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 when the calling partition did not open the device:
/// `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x236534-0x236538] [OFW-4.93 lv1 a:0x2371F0-0x2371FC].
pub const MMIO_UNMAP_NOT_OPEN_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The r3 for device 0 of bus 1, which the partition holds open:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r5 marked
/// [OFW-4.93 lv1 a:0x237238-0x237250].
pub const MMIO_UNMAP_DEVICE_0_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The r3 when no mapping of the caller in a region of the device holds
/// the address: `LV1_NO_ENTRY` (-6), with r5 marked
/// [OFW-4.93 lv1 a:0x228B58-0x228B60] [OFW-4.93 lv1 a:0x2371F0-0x23720C].
pub const MMIO_UNMAP_NO_MAPPING_R3: u64 = 0x0000_0004_FFFF_FFFA;
