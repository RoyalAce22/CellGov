//! The facts of `allocate_device_dma_region`: its checks and answers, the
//! regions that lv1 gave the GameOS kernel's boot, and the slots of
//! devices 1 and 2.
//!
//! The access check of the call is in
//! `docs/reference/facts/lv1/network.md`, section `The access check`.
//!
//! Facts: `docs/reference/facts/lv1/device_bus.md`, sections
//! `allocate_device_dma_region`, `The DMA region allocate path`,
//! `The DMA region allocate function of a device`,
//! `The DMA region entry of device 0`, `The DMA region pool`,
//! `The DMA region slots of devices 1 and 2`,
//! `The devices of the DMA region slots`,
//! `The DMA region pool of each device`,
//! `The I/O segments of the DMA region allocators`,
//! `The order of the DMA regions` and
//! `The 4.93 kernel's DMA region allocate call`.

use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_WRONG_STATE};

/// The handler of hypercall 174 in one firmware's lv1.
///
/// The handler returns 0 in r5 to r10, and 0 in r4 on a failure. When lv1
/// cannot allocate the region object, the device's entry returns
/// `LV1_RESOURCE_SHORTAGE` (-2). No input of the call selects that case.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `allocate_device_dma_region`, `The DMA region allocate path` and
/// `The DMA region entry of device 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaRegionHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `allocate_device_dma_region` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 174 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const DMA_REGION_HANDLERS: &[DmaRegionHandler] = &[DmaRegionHandler {
    firmware: "4.93",
    handler: 0x306A6C,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn dma_region_handler(firmware: &str) -> Option<&'static DmaRegionHandler> {
    DMA_REGION_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `allocate_device_dma_region` for a bus id above
/// [`OPEN_DEVICE_BUS_MAX`]: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3
/// marked in the high word [OFW-4.93 lv1 a:0x306BE8-0x306BF4].
///
/// Bit 32 marks r3, bit 33 r4, bit 34 r5, bit 35 r6 and bit 36 r7.
///
/// [`OPEN_DEVICE_BUS_MAX`]: super::OPEN_DEVICE_BUS_MAX
pub const DMA_REGION_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The largest flags value that the handler passes, unsigned
/// [OFW-4.93 lv1 a:0x306B14-0x306B18].
pub const DMA_REGION_FLAGS_MAX: u64 = 3;

/// The r3 for flags above [`DMA_REGION_FLAGS_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r7 marked
/// [OFW-4.93 lv1 a:0x306BFC-0x306C08].
pub const DMA_REGION_FLAGS_RANGE_R3: u64 = 0x0000_0010_FFFF_FFEF;

/// The r3 for bus id 0: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x236420-0x236428] [OFW-4.93 lv1 a:0x2370B8-0x2370E4].
pub const DMA_REGION_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 when the calling partition did not open the device:
/// `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x236534-0x236538] [OFW-4.93 lv1 a:0x2370B8-0x2370C4].
pub const DMA_REGION_NOT_OPEN_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The r3 for device 0 of bus 1 with flags other than 0:
/// `LV1_UNSUPPORTED_PARAMETER_VALUE` (-15), with r7 marked
/// [OFW-4.93 lv1 a:0x237018-0x237024].
pub const DMA_REGION_FLAGS_R3: u64 = 0x0000_0010_FFFF_FFF1;

/// The r3 for a size of 0 or a size that is not a multiple of the page:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r5 marked
/// [OFW-4.93 lv1 a:0x226928-0x226930] [OFW-4.93 lv1 a:0x2370B8-0x2370E4].
pub const DMA_REGION_SIZE_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The r3 for a page shift that is not in [`DMA_REGION_PAGE_SHIFTS`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r6 marked
/// [OFW-4.93 lv1 a:0x226964-0x22696C] [OFW-4.93 lv1 a:0x2370B8-0x2370E4].
pub const DMA_REGION_PAGE_SHIFT_R3: u64 = 0x0000_0008_FFFF_FFEF;

/// The page shifts that the device's allocate function accepts: pages of
/// 4 KB, 64 KB, 1 MB and 16 MB [OFW-4.93 lv1 a:0x226850-0x22687C].
pub const DMA_REGION_PAGE_SHIFTS: [u64; 4] = [12, 16, 20, 24];

/// The largest rounded size that the pool function accepts
/// [OFW-4.93 lv1 a:0x22D420-0x22D42C] [OFW-4.93 lv1 a:0x22D4C0-0x22D4CC].
pub const DMA_REGION_SIZE_MAX: u64 = 1 << 32;

/// The r3 for a rounded size above [`DMA_REGION_SIZE_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), zero-extended
/// [OFW-4.93 lv1 a:0x22D4D0] [OFW-4.93 lv1 a:0x2370B8-0x2370C4].
pub const DMA_REGION_TOO_LARGE_R3: u64 = zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The size that the pool function searches for, from the nonzero size
/// `size`.
///
/// A power of two stays as it is [OFW-4.93 lv1 a:0x22D404-0x22D41C].
/// Another size becomes twice its highest set bit
/// [OFW-4.93 lv1 a:0x22D4B8-0x22D4BC] [OFW-4.93 lv1 a:0x22D56C-0x22D570].
/// lv1 doubles at 64 bits, so a size above 2^63 that is not a power of
/// two becomes 0.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The DMA region pool`.
pub const fn dma_region_rounded_size(size: u64) -> u64 {
    if size == 0 {
        return 0;
    }
    let top = 1u64 << (63 - size.leading_zeros());
    if top == size {
        size
    } else {
        top.wrapping_shl(1)
    }
}

/// The r3 of the size and page shift checks for `size` and `page_shift`,
/// or `None` when they pass.
///
/// The checks run in this order:
/// 1. a size of 0 gets [`DMA_REGION_SIZE_R3`];
/// 2. a page shift that is not in [`DMA_REGION_PAGE_SHIFTS`] gets
///    [`DMA_REGION_PAGE_SHIFT_R3`];
/// 3. a size that is not a multiple of the page gets
///    [`DMA_REGION_SIZE_R3`];
/// 4. a rounded size above [`DMA_REGION_SIZE_MAX`] gets
///    [`DMA_REGION_TOO_LARGE_R3`].
///
/// lv1 compares each value at 64 bits.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `The DMA region allocate function of a device` and
/// `The DMA region pool`.
pub const fn dma_region_shape_r3(size: u64, page_shift: u64) -> Option<u64> {
    if size == 0 {
        return Some(DMA_REGION_SIZE_R3);
    }
    let shifts = DMA_REGION_PAGE_SHIFTS;
    if page_shift != shifts[0]
        && page_shift != shifts[1]
        && page_shift != shifts[2]
        && page_shift != shifts[3]
    {
        return Some(DMA_REGION_PAGE_SHIFT_R3);
    }
    if !size.is_multiple_of(1u64 << page_shift) {
        return Some(DMA_REGION_SIZE_R3);
    }
    if dma_region_rounded_size(size) > DMA_REGION_SIZE_MAX {
        return Some(DMA_REGION_TOO_LARGE_R3);
    }
    None
}

/// The DMA region that the console's lv1 gave one call of the GameOS
/// kernel's boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameOsDmaRegion {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The bus id of the call.
    pub bus: u64,
    /// The device id of the call.
    pub device: u64,
    /// The size of the call, in bytes.
    pub size: u64,
    /// The page shift of the call.
    pub page_shift: u64,
    /// The bus address that lv1 returned in r4.
    pub address: u64,
}

/// Each region of a kernel's boot calls, by firmware.
///
/// The rows of one device are in the order of the device's calls. The
/// rows are these:
/// - The network device's 1 MB region of 1 MB pages. The capture
///   [`DMA_REGION_CAPTURE`] finds it in the device's list, with the game
///   OS partition at +8 and the address at +48.
/// - Device 1's five regions. The capture [`DMA_SLOTS_CAPTURE`] finds
///   them in the device's list and in the device's slots 0 to 4, in this
///   order.
/// - Device 2's five regions. The capture [`MMIO_DEVICE_2_CAPTURE`] finds
///   them in the device's list and in the device's slots 0 to 4, in this
///   order.
///
/// The address of a region depends on the state of its device's pool,
/// which CellGov does not model. So a row holds only for a call that
/// comes in the captured order. Each device takes its addresses from a
/// space of its own, and a row of one device says nothing of another
/// device.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `The DMA region pool`, `The DMA region pool of each device`,
/// `The I/O segments of the DMA region allocators` and
/// `The order of the DMA regions`.
///
/// [`MMIO_DEVICE_2_CAPTURE`]: super::MMIO_DEVICE_2_CAPTURE
pub const GAME_OS_DMA_REGIONS: &[GameOsDmaRegion] = &[
    GameOsDmaRegion {
        firmware: "4.93",
        bus: 1,
        device: 0,
        size: 0x10_0000,
        page_shift: 20,
        address: 0xC000_0000,
    },
    GameOsDmaRegion {
        firmware: "4.93",
        bus: 1,
        device: 1,
        size: 0x4_0000,
        page_shift: 16,
        address: 0xC000_0000,
    },
    GameOsDmaRegion {
        firmware: "4.93",
        bus: 1,
        device: 1,
        size: 0x8_0000,
        page_shift: 16,
        address: 0xC008_0000,
    },
    GameOsDmaRegion {
        firmware: "4.93",
        bus: 1,
        device: 1,
        size: 0x80_0000,
        page_shift: 16,
        address: 0xC080_0000,
    },
    GameOsDmaRegion {
        firmware: "4.93",
        bus: 1,
        device: 1,
        size: 0x80_0000,
        page_shift: 20,
        address: 0xD000_0000,
    },
    GameOsDmaRegion {
        firmware: "4.93",
        bus: 1,
        device: 1,
        size: 0x1_0000,
        page_shift: 12,
        address: 0xE000_0000,
    },
    GameOsDmaRegion {
        firmware: "4.93",
        bus: 1,
        device: 2,
        size: 0x4_0000,
        page_shift: 16,
        address: 0xC000_0000,
    },
    GameOsDmaRegion {
        firmware: "4.93",
        bus: 1,
        device: 2,
        size: 0x8_0000,
        page_shift: 16,
        address: 0xC008_0000,
    },
    GameOsDmaRegion {
        firmware: "4.93",
        bus: 1,
        device: 2,
        size: 0x80_0000,
        page_shift: 16,
        address: 0xC080_0000,
    },
    GameOsDmaRegion {
        firmware: "4.93",
        bus: 1,
        device: 2,
        size: 0x80_0000,
        page_shift: 20,
        address: 0xD000_0000,
    },
    GameOsDmaRegion {
        firmware: "4.93",
        bus: 1,
        device: 2,
        size: 0x1_0000,
        page_shift: 12,
        address: 0xE000_0000,
    },
];

/// The devices of bus 1 whose regions lv1 also keeps in a slot object:
/// devices 1 and 2 [OFW-4.93 lv1 a:0x237108-0x23711C].
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `The DMA region slots of devices 1 and 2` and
/// `The devices of the DMA region slots`.
pub const DMA_SLOT_DEVICES: [u64; 2] = [1, 2];

/// The number of slots in the slot object of device 1 or 2
/// [OFW-4.93 lv1 a:0x23D54C-0x23D578].
///
/// When no slot is free, the slot function frees the new region and
/// returns `LV1_RESOURCE_SHORTAGE` (-2). A failure of the pool comes
/// first.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The DMA region slots of devices 1 and 2`.
pub const DMA_SLOT_COUNT: usize = 6;

/// The regions that lv1 gave the kernel's boot calls for device `device`
/// of bus `bus`, in the order of the calls.
pub fn game_os_dma_regions(
    firmware: &str,
    bus: u64,
    device: u64,
) -> impl Iterator<Item = GameOsDmaRegion> + '_ {
    GAME_OS_DMA_REGIONS.iter().copied().filter(move |region| {
        region.firmware == firmware && region.bus == bus && region.device == device
    })
}

/// The console capture of the DMA regions that lv1 holds for the network
/// device.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const DMA_REGION_CAPTURE: &str = "lv1_device_dma_region";

/// The console capture of device 1's slot object, the device and its DMA
/// regions.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const DMA_SLOTS_CAPTURE: &str = "lv1_device_dma_slots";

/// The console capture of the address allocators of devices 0, 1 and 2
/// of bus 1, their blocks, and lv1's global I/O segment table.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const DMA_SEGMENTS_CAPTURE: &str = "lv1_device_dma_segments";
