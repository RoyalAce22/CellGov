//! The facts of the DMA region and DMA mapping hypercalls for devices 2,
//! 3 and 4 of the storage bus.
//!
//! Device 2 is the Blu-ray drive. Device 4 wraps device 3, the disk. A
//! region of each device is a region of the bus 1 device of its
//! controller, and lv1 returns the address of that region. lv1 makes a
//! second region for the bus 1 device of storage device 0.
//!
//! Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
//! `topic:lv1.device_bus.dma_region_of_storage_device_4`,
//! `topic:lv1.device_bus.dma_region_allocate_path`,
//! `topic:lv1.device_bus.dma_map_of_storage_device_4`,
//! `topic:lv1.device_bus.dma_unmap_of_storage_device_4`,
//! `topic:lv1.device_bus.dma_free_of_storage_device_4`.

use std::ops::Range;

use super::{DmaAllocator, STORAGE_BUS};
use crate::lv1::storage_device_read::{DISK_DEVICE_ID, FLASH_DEVICE_ID};

/// A storage device whose DMA region and mapping paths CellGov read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageDmaDevice {
    /// The device id on the storage bus.
    pub device: u64,
    /// The largest count of entries that lv1 holds for itself in each
    /// table of [`STORAGE_DMA_TABLE_ENTRIES`] that the device uses.
    pub lv1_entries_max: usize,
}

/// Each storage device whose DMA paths CellGov read, by device id.
///
/// The drive has tables of its own. Devices 3 and 4 use the tables of the
/// disk. Each device that uses a table gives it at most two entries of lv1:
/// - the buffer that lv1 allocates and maps while the device has none
///   [OFW-4.93 lv1 a:0x255638-0x255644] [OFW-4.93 lv1 a:0x2556B0-0x2556D8];
/// - the buffer that lv1's own storage driver allocates and maps for
///   partition 1 when it opens the device
///   [OFW-4.93 lv1 a:0x2AC324-0x2AC364] [OFW-4.93 lv1 a:0x2AC3AC-0x2AC3C4].
///
/// Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
/// `topic:lv1.device_bus.entries_of_the_disks_dma_tables`.
pub const STORAGE_DMA_DEVICES: &[StorageDmaDevice] = &[
    StorageDmaDevice {
        device: 2,
        lv1_entries_max: 2,
    },
    StorageDmaDevice {
        device: 3,
        lv1_entries_max: 4,
    },
    StorageDmaDevice {
        device: 4,
        lv1_entries_max: 4,
    },
];

/// The device whose id stands for the address allocator and the tables
/// from which lv1 serves the DMA calls for device `device` of bus `bus`.
///
/// Storage device 4 passes each call to the disk that it wraps, so devices
/// 3 and 4 share one allocator and one pair of tables, and 4 stands for
/// both. Each other device stands for itself.
///
/// Facts: `topic:lv1.device_bus.dma_region_of_storage_device_4`,
/// `topic:lv1.device_bus.dma_map_of_storage_device_4`.
pub const fn dma_pool_device(bus: u64, device: u64) -> u64 {
    if bus == STORAGE_BUS && device == DISK_DEVICE_ID {
        FLASH_DEVICE_ID
    } else {
        device
    }
}

/// The row of [`STORAGE_DMA_DEVICES`] for device `device` of the storage
/// bus, if any.
pub fn storage_dma_device(device: u64) -> Option<&'static StorageDmaDevice> {
    STORAGE_DMA_DEVICES.iter().find(|row| row.device == device)
}

/// The address allocator of the partition's DMA regions of each device of
/// [`STORAGE_DMA_DEVICES`] at 4.93, and [`STORAGE_PAIR_DMA_ALLOCATOR`].
///
/// The allocator of a device is that of its controller.
///
/// Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
/// `topic:lv1.device_bus.dma_region_of_storage_device_4`.
pub const STORAGE_DMA_ALLOCATORS: &[DmaAllocator] = &[
    STORAGE_PAIR_DMA_ALLOCATOR,
    DmaAllocator {
        firmware: "4.93",
        bus: STORAGE_BUS,
        device: 2,
        range_base: 0x2_4000_0000,
        range_size: 0x4000_0000,
        pool_base: 0x2_0000_0000,
        block_scale: 0x80,
    },
    DmaAllocator {
        firmware: "4.93",
        bus: STORAGE_BUS,
        device: 3,
        range_base: 0x3_4000_0000,
        range_size: 0x4000_0000,
        pool_base: 0x3_0000_0000,
        block_scale: 0x80,
    },
    DmaAllocator {
        firmware: "4.93",
        bus: STORAGE_BUS,
        device: 4,
        range_base: 0x3_4000_0000,
        range_size: 0x4000_0000,
        pool_base: 0x3_0000_0000,
        block_scale: 0x80,
    },
];

/// The address allocator of the partition's second regions, those of storage
/// device 0's bus 1 device, at 4.93.
///
/// The devices of [`STORAGE_DMA_DEVICES`] share it. lv1 also gives it to the
/// pools of the word 14. CellGov answers no DMA call for storage device 0,
/// whose row it is, or for a device of those pools.
///
/// Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
/// `lv1.device_bus.dma_map_of_storage_device_4.23`,
/// `lv1.device_bus.dma_map_of_storage_device_4.24`,
/// `lv1.device_bus.dma_region_pool_of_each_device.range_sizes`,
/// `lv1.device_bus.dma_region_pool_of_each_device.shared_allocator`.
pub const STORAGE_PAIR_DMA_ALLOCATOR: DmaAllocator = DmaAllocator {
    firmware: "4.93",
    bus: STORAGE_BUS,
    device: 0,
    range_base: 0x7_4000_0000,
    range_size: 0x4000_0000,
    pool_base: 0x7_0000_0000,
    block_scale: 0x80,
};

/// The count of entries in the table of DMA regions of the drive and of
/// the disk, and in the table of DMA mappings of each.
///
/// lv1 fails a call that finds no free entry
/// [OFW-4.93 lv1 a:0x2587B4-0x258814] [OFW-4.93 lv1 a:0x25820C-0x258270].
///
/// Facts: `topic:lv1.device_bus.dma_of_storage_device_2`.
pub const STORAGE_DMA_TABLE_ENTRIES: usize = 64;

/// The r3 of `allocate_device_dma_region` for a device id of bus 4 above
/// 6, other than -1: `LV1_NO_ENTRY` (-6), with r4 marked
/// [OFW-4.93 lv1 a:0x236464-0x236474] [OFW-4.93 lv1 a:0x2370B8-0x2370E4].
pub const DMA_REGION_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 of `map_device_dma_region` for a device id of bus 4 above 6,
/// other than -1: `LV1_NO_ENTRY` (-6), with r4 marked
/// [OFW-4.93 lv1 a:0x236464-0x236474] [OFW-4.93 lv1 a:0x236E1C-0x236E38].
pub const DMA_MAP_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 of `unmap_device_dma_region` for a device id of bus 4 above 6,
/// other than -1: `LV1_NO_ENTRY` (-6), with r4 marked
/// [OFW-4.93 lv1 a:0x236464-0x236474] [OFW-4.93 lv1 a:0x236CFC-0x236D18].
pub const DMA_UNMAP_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The r3 of `free_device_dma_region` for a device id of bus 4 above 6,
/// other than -1: `LV1_NO_ENTRY` (-6), with r4 marked
/// [OFW-4.93 lv1 a:0x236464-0x236474] [OFW-4.93 lv1 a:0x236EC8-0x236EE4].
pub const DMA_FREE_NO_DEVICE_R3: u64 = 0x0000_0002_FFFF_FFFA;

/// The bus addresses from which lv1 takes its own DMA regions of the
/// controller of each device of [`STORAGE_DMA_DEVICES`] at 4.93.
///
/// lv1 takes a region from this range only while the partition id of its
/// current object is 0 or 1. For another id, it takes the region from the
/// device's range of [`STORAGE_DMA_ALLOCATORS`]
/// [OFW-4.93 lv1 a:0x22CF5C-0x22CF7C] [OFW-4.93 lv1 a:0x22A748-0x22A834].
///
/// Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
/// `topic:lv1.device_bus.dma_map_of_storage_device_4`,
/// `lv1.device_bus.dma_bus_address.1`.
pub const STORAGE_LV1_BUS_ADDRESSES: Range<u64> = 0xA000_0000..0xC000_0000;

#[cfg(test)]
#[path = "tests/storage_dma_tests.rs"]
mod tests;
