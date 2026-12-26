use super::*;
use crate::lv1::device_bus::{dma_allocator, DMA_REGION_HANDLERS, DMA_SEGMENT_SHIFT};
use crate::lv1::storage_registration::registration;

/// The device id of the disk that device 4 wraps.
const DISK: u64 = 3;

/// The number of the disk's controller: the port of a disk is
/// 2 x controller + target.
///
/// Facts: `lv1.device_bus.dma_region_of_storage_device_4.10`,
/// `lv1.device_bus.dma_region_of_storage_device_4.11`.
fn disk_controller() -> u64 {
    let table = registration("4.93").expect("the 4.93 registration");
    let disk = table.device(DISK).expect("the disk");
    // lv1 wraps a device of type 0 whose port is 2
    // [OFW-4.93 lv1 a:0x288144-0x288198].
    assert_eq!((disk.kind, disk.port), (0, 2));
    disk.port / 2
}

#[test]
fn the_storage_allocator_is_that_of_the_captured_disks_controller() {
    // Facts: `lv1.device_bus.dma_region_of_storage_device_4.19`,
    // `lv1.device_bus.dma_region_of_storage_device_4.20`,
    // `lv1.device_bus.dma_region_of_storage_device_4.21`,
    // `lv1.device_bus.dma_region_of_storage_device_4.22`,
    // `lv1.device_bus.dma_region_pool_of_each_device.20`.
    assert_eq!(disk_controller(), 1);
    let base = 3 << 32;
    assert_eq!(STORAGE_DMA_ALLOCATOR.pool_base, base);
    assert_eq!(STORAGE_DMA_ALLOCATOR.range_base, base + (1 << 30));
    assert_eq!(STORAGE_DMA_ALLOCATOR.range_size, 1 << 30);
    assert_eq!(STORAGE_DMA_ALLOCATOR.block_scale, 128);
}

#[test]
fn each_bound_of_the_storage_allocators_ranges_has_its_bus_address() {
    // Facts: `lv1.device_bus.dma_map_of_storage_device_4.25`.
    let lv1_start = (3 << 32) + 0x2000_0000;
    let first = STORAGE_DMA_ALLOCATOR.segments().start << DMA_SEGMENT_SHIFT;
    let cases = [
        ("first segment of the partition's range", first, 0xC000_0000),
        (
            "lv1 range end",
            lv1_start + 0x2000_0000,
            STORAGE_LV1_BUS_ADDRESSES.end,
        ),
        (
            "lv1 range start",
            lv1_start,
            STORAGE_LV1_BUS_ADDRESSES.start,
        ),
    ];
    assert_eq!(cases.len(), 3);
    for (name, address, bus_address) in cases {
        assert_eq!(
            STORAGE_DMA_ALLOCATOR.bus_address(address),
            bus_address,
            "{name}: 0x{address:X}"
        );
    }
}

#[test]
fn only_storage_device_4_has_a_dma_allocator_on_bus_4_at_each_read_firmware() {
    assert!(!DMA_REGION_HANDLERS.is_empty());
    for handler in DMA_REGION_HANDLERS {
        let with_allocator: Vec<u64> = (0..=6)
            .chain([u64::MAX])
            .filter(|&device| dma_allocator(handler.firmware, STORAGE_BUS, device).is_some())
            .collect();
        assert_eq!(with_allocator, [DMA_STORAGE_DEVICE], "{}", handler.firmware);
    }
    // No read gives the allocator of another firmware.
    assert_eq!(dma_allocator("4.92", STORAGE_BUS, DMA_STORAGE_DEVICE), None);
}
