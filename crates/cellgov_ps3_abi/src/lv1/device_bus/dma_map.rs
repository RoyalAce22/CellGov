//! The facts of `map_device_dma_region`: the checks, the regions of lv1's
//! own partition, and the mapping of the GameOS kernel's boot.
//!
//! The facts come from the 4.93 `lv1.self` and the 4.93 LV2 kernel, read
//! with `cellgov dev disasm`, and from captures of the reference console.
//!
//! Facts: `docs/reference/facts/lv1/device_bus.md`, sections
//! `map_device_dma_region`, `The DMA map function`,
//! `The device's DMA map function`, `Device 0's DMA map entry at +168`,
//! `The DMA mapping function`, `The DMA map of devices 1 and 2 of bus 1`,
//! `The IOPTE writes of a DMA map` and
//! ``The 4.93 kernel's call of `map_device_dma_region` ``.

use std::ops::RangeInclusive;

use crate::lv1::status::{zero_extended, LV1_WRONG_STATE};

/// The handler of hypercall 176 in one firmware's lv1.
///
/// The handler returns 0 in r4 to r10. A failed allocation after the
/// IOPTE writes returns `LV1_RESOURCE_SHORTAGE`, and no input of the
/// call selects that case.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `map_device_dma_region`, `The DMA map function`,
/// `The device's DMA map function` and `Device 0's DMA map entry at +168`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaMapHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `map_device_dma_region` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 176 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const DMA_MAP_HANDLERS: &[DmaMapHandler] = &[DmaMapHandler {
    firmware: "4.93",
    handler: 0x306770,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn dma_map_handler(firmware: &str) -> Option<&'static DmaMapHandler> {
    DMA_MAP_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `map_device_dma_region` for a bus id above
/// [`OPEN_DEVICE_BUS_MAX`]: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3
/// marked in the high word [OFW-4.93 lv1 a:0x306904-0x306910].
///
/// Bit 32 marks r3, bit 33 r4, bit 34 r5, bit 35 r6, bit 36 r7 and bit
/// 37 r8.
///
/// [`OPEN_DEVICE_BUS_MAX`]: super::OPEN_DEVICE_BUS_MAX
pub const DMA_MAP_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The IOPTE flags that the handler passes: bits 0 to 4 and bit 52, in
/// the bit order in which bit 0 is the most significant
/// [OFW-4.93 lv1 a:0x306820-0x30682C].
pub const DMA_MAP_FLAGS_MASK: u64 = 0xF800_0000_0000_0800;

/// The r3 for flags that set a bit outside [`DMA_MAP_FLAGS_MASK`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r8 marked
/// [OFW-4.93 lv1 a:0x306830-0x30683C].
pub const DMA_MAP_FLAGS_R3: u64 = 0x0000_0020_FFFF_FFEF;

/// The r3 for bus id 0: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x236420-0x236428] [OFW-4.93 lv1 a:0x236E1C-0x236E38].
pub const DMA_MAP_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 when the calling partition did not open the device:
/// `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x236534-0x236538] [OFW-4.93 lv1 a:0x236D88].
pub const DMA_MAP_NOT_OPEN_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The r3 when no region of the device holds the bus address:
/// `LV1_NO_ENTRY` (-6), with r6 marked
/// [OFW-4.93 lv1 a:0x227444-0x22744C] [OFW-4.93 lv1 a:0x236DC8-0x236DE4].
pub const DMA_MAP_NO_REGION_R3: u64 = 0x0000_0008_FFFF_FFFA;

/// The r3 for a length of 0, a length above the region's size, or a
/// length that is not a multiple of the page:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r7 marked
/// [OFW-4.93 lv1 a:0x2273E8-0x2273F0] [OFW-4.93 lv1 a:0x236DC8-0x236DE4].
pub const DMA_MAP_LENGTH_R3: u64 = 0x0000_0010_FFFF_FFEF;

/// The r3 for a range that fails [`dma_map_range_free`]: `LV1_BUSY`
/// (-9), with r6 marked [OFW-4.93 lv1 a:0x2273F8-0x227400]
/// [OFW-4.93 lv1 a:0x236DC8-0x236DE4].
pub const DMA_MAP_BUSY_R3: u64 = 0x0000_0008_FFFF_FFF7;

/// The r3 for a bus address that is not a multiple of the page:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r6 marked
/// [OFW-4.93 lv1 a:0x227408-0x227410] [OFW-4.93 lv1 a:0x236DC8-0x236DE4].
pub const DMA_MAP_BUS_ALIGNMENT_R3: u64 = 0x0000_0008_FFFF_FFEF;

/// The r3 for a logical partition address that is not a multiple of the
/// page: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r5 marked
/// [OFW-4.93 lv1 a:0x227418-0x227420] [OFW-4.93 lv1 a:0x236DC8-0x236DE4].
pub const DMA_MAP_LPAR_ALIGNMENT_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The bus addresses to which the device's entry at +120 gives an I/O
/// address [OFW-4.93 lv1 a:0x22D71C-0x22D760].
pub const DMA_MAP_IO_BUS_ADDRESSES: RangeInclusive<u64> = 0x8000_0000..=0xFFFF_FFFF;

/// The value of the device's 32-bit word at +160 for which the entry at
/// +120 gives no I/O address and returns -17
/// [OFW-4.93 lv1 a:0x22D718-0x22D738].
///
/// Devices 0, 1 and 2 of bus 1 hold another value in that word.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `Device 0's DMA map entry at +168` and
/// `The DMA map of devices 1 and 2 of bus 1`.
pub const DMA_MAP_NO_IO_WORD: u32 = 16;

/// The devices of bus 1 whose map path the lookup of bus 1 reaches:
/// devices 0, 1 and 2 [OFW-4.93 lv1 a:0x235D98-0x235DB8].
///
/// Another device id takes another path. No capture reads the device
/// that such a path gives.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The DMA map of devices 1 and 2 of bus 1`.
pub const DMA_MAP_DEVICES: [u64; 3] = [0, 1, 2];

/// Whether the range check passes the `length` bytes at `bus_address`
/// in the region of `region_size` bytes at `region_address`.
///
/// `mappings` gives the offset in the region and the length of each
/// mapping of the region. The check fails in these cases
/// [OFW-4.93 lv1 a:0x2257C4-0x225848]:
/// - the bus address is below the region;
/// - the end of the range is past the end of the region;
/// - the range overlaps a mapping.
///
/// lv1 adds and compares each value at 64 bits, unsigned.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The device's DMA map function`.
pub fn dma_map_range_free(
    region_address: u64,
    region_size: u64,
    mappings: impl IntoIterator<Item = (u64, u64)>,
    bus_address: u64,
    length: u64,
) -> bool {
    if region_address > bus_address
        || bus_address.wrapping_add(length) > region_address.wrapping_add(region_size)
    {
        return false;
    }
    if length == 0 {
        return true;
    }
    let offset = bus_address - region_address;
    let end = offset.wrapping_add(length);
    mappings.into_iter().all(|(start, len)| {
        if offset >= start {
            start.wrapping_add(len) <= offset
        } else {
            end <= start
        }
    })
}

/// The r3 of the page checks for `bus_address`, `lpar_address` and
/// `length` in a region whose pages hold 2^`page_shift` bytes, or `None`
/// when they pass.
///
/// The checks run in this order
/// [OFW-4.93 lv1 a:0x22732C-0x227358]:
/// 1. a bus address that is not a multiple of the page gets
///    [`DMA_MAP_BUS_ALIGNMENT_R3`];
/// 2. a logical partition address that is not a multiple of the page
///    gets [`DMA_MAP_LPAR_ALIGNMENT_R3`];
/// 3. a length that is not a multiple of the page gets
///    [`DMA_MAP_LENGTH_R3`].
///
/// The page shift is one of [`DMA_REGION_PAGE_SHIFTS`], because the
/// allocate function accepts no other.
///
/// [`DMA_REGION_PAGE_SHIFTS`]: super::DMA_REGION_PAGE_SHIFTS
pub const fn dma_map_alignment_r3(
    bus_address: u64,
    lpar_address: u64,
    length: u64,
    page_shift: u64,
) -> Option<u64> {
    let page = 1u64 << page_shift;
    if !bus_address.is_multiple_of(page) {
        Some(DMA_MAP_BUS_ALIGNMENT_R3)
    } else if !lpar_address.is_multiple_of(page) {
        Some(DMA_MAP_LPAR_ALIGNMENT_R3)
    } else if !length.is_multiple_of(page) {
        Some(DMA_MAP_LENGTH_R3)
    } else {
        None
    }
}

/// A DMA region that lv1 holds for itself in one firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lv1DmaRegion {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The bus id of the region's device.
    pub bus: u64,
    /// The device id of the region's device.
    pub device: u64,
    /// The bus address of the region.
    pub address: u64,
    /// The size of the region, in bytes.
    pub size: u64,
    /// The page shift of the region.
    pub page_shift: u64,
}

/// Each region of lv1's own partition, by firmware.
///
/// The 4.93 row is region 1 of the capture [`DMA_REGION_CAPTURE`], which
/// holds partition 0 at +8. lv1 holds no region of its own for devices 1
/// and 2 of bus 1.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The DMA map of devices 1 and 2 of bus 1`.
///
/// [`DMA_REGION_CAPTURE`]: super::DMA_REGION_CAPTURE
pub const LV1_DMA_REGIONS: &[Lv1DmaRegion] = &[Lv1DmaRegion {
    firmware: "4.93",
    bus: 1,
    device: 0,
    address: 0xA000_0000,
    size: 0x8000,
    page_shift: 12,
}];

/// The region of lv1's own partition that holds `bus_address` for device
/// `device` of bus `bus`, or `None` when no capture gives one.
pub fn lv1_dma_region(
    firmware: &str,
    bus: u64,
    device: u64,
    bus_address: u64,
) -> Option<&'static Lv1DmaRegion> {
    LV1_DMA_REGIONS.iter().find(|region| {
        region.firmware == firmware
            && region.bus == bus
            && region.device == device
            && region.address <= bus_address
            && bus_address - region.address < region.size
    })
}

/// The mapping that the console's lv1 made for one call of the GameOS
/// kernel's boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsDmaMapping {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The bus id of the call.
    pub bus: u64,
    /// The device id of the call.
    pub device: u64,
    /// The bus address of the call.
    pub bus_address: u64,
    /// The logical partition address of the call.
    pub lpar_address: u64,
    /// The length of the call, in bytes.
    pub length: u64,
}

/// Each mapping of a kernel's boot calls, by firmware, in the order of
/// the calls.
///
/// The 4.93 rows are these:
/// - The one mapping of the network device's region at 0xC0000000. The
///   capture [`DMA_MAP_CAPTURE`] finds it in the region's list, with the
///   offset 0 at +40, the address at +48 and the length at +56.
/// - The 64 KB pages of devices 1 and 2: seven pages in the region at
///   0xC0080000 of each device, then two pages in the region at
///   0xC0000000 of each device. The capture [`DMA_MAPPINGS_CAPTURE`] finds
///   each of them in its region's list, with the same fields.
/// - The one mapping of device 1's region at 0xC0800000 and the one
///   mapping of device 2's region at 0xD0000000. The capture
///   [`DMA_MAPPINGS_CAPTURE`] finds each of them in its region's list.
///   CellGov's boot of the 4.93 kernel stops before these two calls, and
///   no record gives the order of the two.
///
/// lv1 keeps each region's list sorted by offset. The order of a list
/// gives no order of the calls.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `The DMA mapping function` and
/// ``The 4.93 kernel's call of `map_device_dma_region` ``.
pub const GAME_OS_DMA_MAPPINGS: &[GameOsDmaMapping] = &[
    GameOsDmaMapping {
        firmware: "4.93",
        bus: 1,
        device: 0,
        bus_address: 0xC000_0000,
        lpar_address: 0x80_0000,
        length: 0x10_0000,
    },
    kernel_page(1, 0xC008_0000, 0x5000_0032_0000),
    kernel_page(1, 0xC009_0000, 0x5000_0033_0000),
    kernel_page(1, 0xC00A_0000, 0x5000_0034_0000),
    kernel_page(1, 0xC00B_0000, 0x5000_0035_0000),
    kernel_page(1, 0xC00C_0000, 0x5000_0036_0000),
    kernel_page(1, 0xC00D_0000, 0x5000_0037_0000),
    kernel_page(1, 0xC00E_0000, 0x90_0000),
    kernel_page(2, 0xC008_0000, 0x5000_0032_0000),
    kernel_page(2, 0xC009_0000, 0x5000_0033_0000),
    kernel_page(2, 0xC00A_0000, 0x5000_0034_0000),
    kernel_page(2, 0xC00B_0000, 0x5000_0035_0000),
    kernel_page(2, 0xC00C_0000, 0x5000_0036_0000),
    kernel_page(2, 0xC00D_0000, 0x5000_0037_0000),
    kernel_page(2, 0xC00E_0000, 0x90_0000),
    kernel_page(1, 0xC000_0000, 0x92_0000),
    kernel_page(1, 0xC001_0000, 0x93_0000),
    kernel_page(2, 0xC000_0000, 0x92_0000),
    kernel_page(2, 0xC001_0000, 0x93_0000),
    kernel_page(1, 0xC080_0000, 0x9A_0000),
    GameOsDmaMapping {
        firmware: "4.93",
        bus: 1,
        device: 2,
        bus_address: 0xD000_0000,
        lpar_address: 0x80_0000,
        length: 0x10_0000,
    },
];

/// The length of each page that the 4.93 kernel maps for devices 1 and 2.
const KERNEL_PAGE: u64 = 0x1_0000;

/// The 4.93 mapping of one 64 KB page of device `device` of bus 1.
const fn kernel_page(device: u64, bus_address: u64, lpar_address: u64) -> GameOsDmaMapping {
    GameOsDmaMapping {
        firmware: "4.93",
        bus: 1,
        device,
        bus_address,
        lpar_address,
        length: KERNEL_PAGE,
    }
}

/// The IOPTE flags of each call that [`GAME_OS_DMA_MAPPINGS`] holds.
///
/// The 4.93 kernel sends each of its calls with these flags. CellGov's
/// boot of the 4.93 kernel sends the call of each row except the last
/// two. The boot stops before it reaches those two calls.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// ``The 4.93 kernel's call of `map_device_dma_region` ``.
pub const GAME_OS_DMA_MAP_FLAGS: u64 = 0xE000_0000_0000_0000;

/// Whether the call at `firmware` with these inputs is a row of
/// [`GAME_OS_DMA_MAPPINGS`] sent with [`GAME_OS_DMA_MAP_FLAGS`].
///
/// A console capture holds the mapping that lv1 made for each row. The
/// IOPTE writes of any other call read lv1's IOMMU state, which no image
/// read or console capture gives.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `The IOPTE writes of a DMA map` and
/// `The DMA map of devices 1 and 2 of bus 1`.
pub fn is_game_os_dma_mapping(
    firmware: &str,
    bus: u64,
    device: u64,
    bus_address: u64,
    lpar_address: u64,
    length: u64,
    flags: u64,
) -> bool {
    flags == GAME_OS_DMA_MAP_FLAGS
        && GAME_OS_DMA_MAPPINGS.iter().any(|row| {
            row.firmware == firmware
                && (
                    row.bus,
                    row.device,
                    row.bus_address,
                    row.lpar_address,
                    row.length,
                ) == (bus, device, bus_address, lpar_address, length)
        })
}

/// The console capture of the mapping that lv1 holds in the network
/// device's game OS region.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const DMA_MAP_CAPTURE: &str = "lv1_device_dma_map";

/// The console capture of the mappings that lv1 holds in the DMA regions
/// of devices 1 and 2 of bus 1.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const DMA_MAPPINGS_CAPTURE: &str = "lv1_device_dma_mappings";
