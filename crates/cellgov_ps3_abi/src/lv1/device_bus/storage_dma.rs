//! The facts of `allocate_device_dma_region` for device 4 of the storage
//! bus.
//!
//! Device 4 wraps device 3, the disk. A region of device 4 is a region of
//! the bus 1 device of the disk's controller, and lv1 returns the address
//! of that region.
//!
//! Facts: `topic:lv1.device_bus.dma_region_of_storage_device_4`,
//! `topic:lv1.device_bus.dma_region_allocate_path`.

use super::{DmaAllocator, STORAGE_BUS};

/// The storage device whose DMA region path CellGov read: device 4, of
/// type 14 in the 4.93 bus table.
pub const DMA_STORAGE_DEVICE: u64 = 4;

/// The address allocator of the partition's DMA regions of
/// [`DMA_STORAGE_DEVICE`] at 4.93.
///
/// It is the allocator of the disk's controller.
///
/// Facts: `topic:lv1.device_bus.dma_region_of_storage_device_4`.
pub const STORAGE_DMA_ALLOCATOR: DmaAllocator = DmaAllocator {
    firmware: "4.93",
    bus: STORAGE_BUS,
    device: DMA_STORAGE_DEVICE,
    range_base: 0x3_4000_0000,
    range_size: 0x4000_0000,
    pool_base: 0x3_0000_0000,
    block_scale: 0x80,
};

/// The r3 of `allocate_device_dma_region` for a device id of bus 4 above
/// 6, other than -1: `LV1_NO_ENTRY` (-6), with r4 marked
/// [OFW-4.93 lv1 a:0x236464-0x236474] [OFW-4.93 lv1 a:0x2370B8-0x2370E4].
pub const DMA_REGION_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

#[cfg(test)]
#[path = "tests/storage_dma_tests.rs"]
mod tests;
