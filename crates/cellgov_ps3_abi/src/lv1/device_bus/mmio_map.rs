//! The facts of `map_device_mmio_region`: the handler and its checks.
//!
//! A failed call returns 0 in r4 to r10. The call does not refuse a range
//! that overlaps a mapping of lv1's own in the region.
//!
//! Facts: `docs/reference/facts/lv1/device_bus.md`, sections
//! `map_device_mmio_region`, `The MMIO map function`,
//! `The device's MMIO map function`, `The MMIO address function` and
//! `The mapping function for an MMIO region`.

use crate::lv1::status::{zero_extended, LV1_WRONG_STATE};

/// The handler of hypercall 172 in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MmioMapHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `map_device_mmio_region` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 172 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const MMIO_MAP_HANDLERS: &[MmioMapHandler] = &[MmioMapHandler {
    firmware: "4.93",
    handler: 0x306D64,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn mmio_map_handler(firmware: &str) -> Option<&'static MmioMapHandler> {
    MMIO_MAP_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `map_device_mmio_region` for a bus id above
/// [`OPEN_DEVICE_BUS_MAX`]: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3
/// marked in the high word [OFW-4.93 lv1 a:0x306ED8-0x306EE4].
///
/// The high-word bits mark the inputs:
/// - bit 32 marks r3;
/// - bit 33 marks r4;
/// - bit 34 marks r5;
/// - bit 35 marks r6;
/// - bit 36 marks r7.
///
/// [`OPEN_DEVICE_BUS_MAX`]: super::OPEN_DEVICE_BUS_MAX
pub const MMIO_MAP_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 for bus id 0: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x236420-0x236428] [OFW-4.93 lv1 a:0x237340-0x237390].
pub const MMIO_MAP_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 when the calling partition did not open the device:
/// `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x236534-0x236538] [OFW-4.93 lv1 a:0x237340-0x23734C].
pub const MMIO_MAP_NOT_OPEN_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The r3 for device 0 of bus 1, which the partition holds open:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r5 marked
/// [OFW-4.93 lv1 a:0x237394-0x2373AC].
pub const MMIO_MAP_DEVICE_0_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The r3 when no region of the device has the bus address:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r5 marked
/// [OFW-4.93 lv1 a:0x228CA4-0x228CAC] [OFW-4.93 lv1 a:0x237340-0x237390].
pub const MMIO_MAP_NO_REGION_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The r3 for a size of 0 or above the region's size:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r6 marked
/// [OFW-4.93 lv1 a:0x228DF4-0x228E00] [OFW-4.93 lv1 a:0x237340-0x237390].
///
/// A size that is not a multiple of the page size gets the same r3.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The MMIO address function`.
pub const MMIO_MAP_SIZE_R3: u64 = 0x0000_0008_FFFF_FFEF;

/// The r3 for a page shift outside [`MMIO_MAP_PAGE_SHIFTS`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r7 marked
/// [OFW-4.93 lv1 a:0x228DE4-0x228DF0] [OFW-4.93 lv1 a:0x237340-0x237390].
pub const MMIO_MAP_PAGE_SHIFT_R3: u64 = 0x0000_0010_FFFF_FFEF;

/// The page shifts that the device's MMIO map function accepts
/// [OFW-4.93 lv1 a:0x228D18-0x228D34].
pub const MMIO_MAP_PAGE_SHIFTS: [u64; 4] = [12, 16, 20, 24];
