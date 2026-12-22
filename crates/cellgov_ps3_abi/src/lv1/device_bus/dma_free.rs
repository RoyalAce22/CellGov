//! The facts of `free_device_dma_region`: the handler, its checks and
//! the 4.93 kernel's calls.
//!
//! The access check of the call is in the facts of
//! `topic:lv1.network.access_check`.
//! For devices 0, 1 and 2 of bus 1, the call finds the device that
//! `map_device_dma_region` finds. The free method releases the bus
//! address as `close_device` does for each region of the partition. No
//! read shows the address that the pool gives after the release.
//!
//! Facts: `hcall:free_device_dma_region`, `topic:lv1.device_bus.dma_region_free_path`,
//! `topic:lv1.device_bus.dma_region_free_function_of_a_device`,
//! `topic:lv1.device_bus.dma_region_free_method`,
//! `topic:lv1.device_bus.dma_region_slot_free_function`,
//! `topic:lv1.device_bus.4_93_kernel_s_dma_region_free_calls`.

use crate::lv1::status::{zero_extended, LV1_WRONG_STATE};

/// The handler of hypercall 175 in one firmware's lv1.
///
/// The handler returns 0 in r4 to r10. The find of the region and the
/// free method check no partition. So the address of a region of lv1's
/// own partition frees that region when it holds no mapping. For device 1
/// or 2, a slot search that finds no slot gives -1 after lv1 freed the
/// region.
///
/// Facts: `hcall:free_device_dma_region`,
/// `topic:lv1.device_bus.dma_region_free_function_of_a_device`,
/// `topic:lv1.device_bus.dma_region_free_method`,
/// `topic:lv1.device_bus.dma_region_slot_free_function`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaFreeHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `free_device_dma_region` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 175 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const DMA_FREE_HANDLERS: &[DmaFreeHandler] = &[DmaFreeHandler {
    firmware: "4.93",
    handler: 0x306918,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn dma_free_handler(firmware: &str) -> Option<&'static DmaFreeHandler> {
    DMA_FREE_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `free_device_dma_region` for a bus id above
/// [`OPEN_DEVICE_BUS_MAX`]: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3
/// marked in the high word [OFW-4.93 lv1 a:0x306A58-0x306A64].
///
/// The high-word bits mark the inputs:
/// - bit 32 marks r3;
/// - bit 33 marks r4;
/// - bit 34 marks r5.
///
/// [`OPEN_DEVICE_BUS_MAX`]: super::OPEN_DEVICE_BUS_MAX
pub const DMA_FREE_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 for bus id 0: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x236420-0x236428] [OFW-4.93 lv1 a:0x236EC8-0x236EE4].
pub const DMA_FREE_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 when the calling partition did not open the device:
/// `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x236534-0x236538] [OFW-4.93 lv1 a:0x236EC8-0x236ED4].
pub const DMA_FREE_NOT_OPEN_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The r3 when no region of the device holds the bus address:
/// `LV1_NO_ENTRY` (-6), with r5 marked
/// [OFW-4.93 lv1 a:0x2263BC-0x2263C4] [OFW-4.93 lv1 a:0x236EC8-0x236EE4].
pub const DMA_FREE_NO_REGION_R3: u64 = 0x0000_0004_FFFF_FFFA;

/// The r3 for a bus address other than the address of the region that
/// holds it: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r5 marked
/// [OFW-4.93 lv1 a:0x22635C-0x226364] [OFW-4.93 lv1 a:0x236EC8-0x236EE4].
pub const DMA_FREE_ADDRESS_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The r3 for a region that holds a mapping: `LV1_BUSY` (-9), with r5
/// marked [OFW-4.93 lv1 a:0x2276B8-0x2276C4]
/// [OFW-4.93 lv1 a:0x22631C-0x226320] [OFW-4.93 lv1 a:0x236EC8-0x236EE4].
pub const DMA_FREE_BUSY_R3: u64 = 0x0000_0004_FFFF_FFF7;
