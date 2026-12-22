//! The facts of `unmap_device_dma_region`: the handler, its checks and
//! the 4.93 kernel's calls.
//!
//! The facts come from the 4.93 `lv1.self` and the 4.93 LV2 kernel, read
//! with `cellgov dev disasm`, and from captures of the reference console.
//!
//! Facts: `hcall:unmap_device_dma_region`, `topic:lv1.device_bus.dma_unmap_function`,
//! `topic:lv1.device_bus.device_s_dma_unmap_function`,
//! `topic:lv1.device_bus.dma_mapping_lookup_at_208`,
//! `topic:lv1.device_bus.device_0_s_dma_unmap_entry_at_184`,
//! `topic:lv1.device_bus.4_93_kernel_s_calls_of_unmap_device_dma_region`,
//! `topic:lv1.network.access_check`.

use crate::lv1::status::{zero_extended, LV1_WRONG_STATE};

/// The handler of hypercall 177 in one firmware's lv1.
///
/// The handler returns 0 in r4 to r10. These facts of the 4.93 handler
/// hold:
/// - The mapping lookup checks no partition. A bus address in a region
///   of lv1's own partition finds lv1's mapping.
/// - For a mapping that `map_device_dma_region` made, the busy check and
///   the page check do not fail.
/// - The IOPTE clear reads the IOMMU state that the IOPTE writes of
///   `map_device_dma_region` read; see [`is_game_os_dma_mapping`].
/// - A failed IOPTE clear unlinks the mapping and returns the failure.
/// - The handler frees no logical partition address.
/// - Each unmap call of the 4.93 kernel names the first byte and the
///   length of one mapping.
///
/// Facts: `hcall:unmap_device_dma_region`, `topic:lv1.device_bus.dma_unmap_function`,
/// `topic:lv1.device_bus.device_s_dma_unmap_function`,
/// `topic:lv1.device_bus.dma_mapping_lookup_at_208`,
/// `topic:lv1.device_bus.device_0_s_dma_unmap_entry_at_184`,
/// `topic:lv1.device_bus.4_93_kernel_s_calls_of_unmap_device_dma_region`.
///
/// [`is_game_os_dma_mapping`]: super::is_game_os_dma_mapping
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaUnmapHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `unmap_device_dma_region` handler.
    pub handler: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 177 in the live 4.93 hypercall
/// table ([`crate::lv1::table::LIVE_TABLE_HANDLERS`]).
pub const DMA_UNMAP_HANDLERS: &[DmaUnmapHandler] = &[DmaUnmapHandler {
    firmware: "4.93",
    handler: 0x30660C,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn dma_unmap_handler(firmware: &str) -> Option<&'static DmaUnmapHandler> {
    DMA_UNMAP_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The r3 of `unmap_device_dma_region` for a bus id above
/// [`OPEN_DEVICE_BUS_MAX`]: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r3
/// marked in the high word [OFW-4.93 lv1 a:0x30675C-0x30676C].
///
/// The high-word bits mark the inputs:
/// - bit 32 marks r3;
/// - bit 33 marks r4;
/// - bit 34 marks r5;
/// - bit 35 marks r6.
///
/// [`OPEN_DEVICE_BUS_MAX`]: super::OPEN_DEVICE_BUS_MAX
pub const DMA_UNMAP_BUS_RANGE_R3: u64 = 0x0000_0001_FFFF_FFEF;

/// The r3 for bus id 0: `LV1_NO_ENTRY` (-6), with r3 marked
/// [OFW-4.93 lv1 a:0x236420-0x236428] [OFW-4.93 lv1 a:0x236CFC-0x236D18].
pub const DMA_UNMAP_NO_BUS_R3: u64 = 0x0000_0001_FFFF_FFFA;

/// The r3 when the calling partition did not open the device:
/// `LV1_WRONG_STATE` (-11), zero-extended
/// [OFW-4.93 lv1 a:0x236534-0x236538] [OFW-4.93 lv1 a:0x236C78].
pub const DMA_UNMAP_NOT_OPEN_R3: u64 = zero_extended(LV1_WRONG_STATE);

/// The r3 when no mapping in a region of the device holds the bus
/// address: `LV1_NO_ENTRY` (-6), with r5 marked
/// [OFW-4.93 lv1 a:0x226680-0x22668C] [OFW-4.93 lv1 a:0x236CB0-0x236CCC].
pub const DMA_UNMAP_NO_MAPPING_R3: u64 = 0x0000_0004_FFFF_FFFA;

/// The r3 for a bus address other than the first byte of the mapping
/// that holds it: `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r5 marked
/// [OFW-4.93 lv1 a:0x226644-0x226650] [OFW-4.93 lv1 a:0x236CB0-0x236CCC].
pub const DMA_UNMAP_ADDRESS_R3: u64 = 0x0000_0004_FFFF_FFEF;

/// The r3 for a length other than the length of the mapping:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r6 marked
/// [OFW-4.93 lv1 a:0x226634-0x226640] [OFW-4.93 lv1 a:0x236CB0-0x236CCC].
pub const DMA_UNMAP_LENGTH_R3: u64 = 0x0000_0008_FFFF_FFEF;
