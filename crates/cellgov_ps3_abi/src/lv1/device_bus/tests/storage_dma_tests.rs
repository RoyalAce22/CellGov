use super::*;
use crate::lv1::device_bus::{dma_allocator, DMA_REGION_HANDLERS, DMA_SEGMENT_SHIFT};
use crate::lv1::storage_registration::registration;

/// The Blu-ray drive.
const DRIVE: u64 = 2;

/// The device id of the disk that device 4 wraps.
const DISK: u64 = 3;

/// The device that wraps the disk.
const FLASH: u64 = 4;

/// The number of the controller of storage device `device`, whose port is
/// 2 x controller + target. Device 4 has the controller of the disk.
///
/// Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
/// `lv1.device_bus.dma_region_of_storage_device_4.10`,
/// `lv1.device_bus.dma_region_of_storage_device_4.11`.
fn controller(device: u64) -> u64 {
    let table = registration("4.93").expect("the 4.93 registration");
    let id = if device == FLASH { DISK } else { device };
    let row = table.device(id).expect("the device");
    // The type 5 is the drive's [OFW-4.93 lv1 a:0x27187C]. lv1 wraps a
    // device of type 0 whose port is 2 [OFW-4.93 lv1 a:0x288144-0x288198].
    let expected = if id == DRIVE { (5, 0) } else { (0, 2) };
    assert_eq!((row.kind, row.port), expected, "{device}");
    row.port / 2
}

fn allocator(device: u64) -> &'static DmaAllocator {
    dma_allocator("4.93", STORAGE_BUS, device).expect("the device's allocator")
}

#[test]
fn each_storage_allocator_is_that_of_the_devices_captured_controller() {
    // Controller 0 takes slot 1 of the system bus object, and another
    // controller takes slot 2. Slot 1 has the pool base 2 x 2^32 and slot
    // 2 has 3 x 2^32.
    //
    // Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
    // `lv1.device_bus.dma_region_of_storage_device_4.19`,
    // `lv1.device_bus.dma_region_of_storage_device_4.20`,
    // `lv1.device_bus.dma_region_of_storage_device_4.21`,
    // `lv1.device_bus.dma_region_of_storage_device_4.22`,
    // `lv1.device_bus.dma_region_pool_of_each_device.range_sizes`.
    for (device, number, base) in [(DRIVE, 0, 2 << 32), (DISK, 1, 3 << 32), (FLASH, 1, 3 << 32)] {
        assert_eq!(controller(device), number, "{device}");
        let expected = DmaAllocator {
            firmware: "4.93",
            bus: 4,
            device,
            range_base: base + (1 << 30),
            range_size: 1 << 30,
            pool_base: base,
            block_scale: 128,
        };
        assert_eq!(allocator(device), &expected);
    }
    // The second regions take slot 7, whose pool base is 7 x 2^32.
    //
    // Facts: `lv1.device_bus.dma_map_of_storage_device_4.22`,
    // `lv1.device_bus.dma_map_of_storage_device_4.23`,
    // `lv1.device_bus.dma_map_of_storage_device_4.24`.
    let second = allocator(0);
    let base = 7 << 32;
    assert_eq!(
        (second.pool_base, second.range_base),
        (base, base + (1 << 30))
    );
    assert_eq!((second.range_size, second.block_scale), (1 << 30, 128));
}

#[test]
fn each_bound_of_the_storage_allocators_ranges_has_its_bus_address() {
    // Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
    // `lv1.device_bus.dma_map_of_storage_device_4.25`.
    for (device, base) in [(DRIVE, 2 << 32), (DISK, 3 << 32), (FLASH, 3 << 32)] {
        let allocator = allocator(device);
        let lv1_start: u64 = base + 0x2000_0000;
        let first = allocator.segments().start << DMA_SEGMENT_SHIFT;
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
                allocator.bus_address(address),
                bus_address,
                "{device} {name}: 0x{address:X}"
            );
        }
    }
}

#[test]
fn the_storage_devices_with_a_dma_row_have_an_allocator_on_bus_4_at_each_read_firmware() {
    let rows: Vec<u64> = STORAGE_DMA_DEVICES.iter().map(|row| row.device).collect();
    assert_eq!(rows, [DRIVE, DISK, FLASH]);
    assert!(!DMA_REGION_HANDLERS.is_empty());
    for handler in DMA_REGION_HANDLERS {
        let with_allocator: Vec<u64> = (0..=6)
            .chain([u64::MAX])
            .filter(|&device| dma_allocator(handler.firmware, STORAGE_BUS, device).is_some())
            .collect();
        // The row of storage device 0 is that of the second regions.
        assert_eq!(
            with_allocator,
            [0, DRIVE, DISK, FLASH],
            "{}",
            handler.firmware
        );
    }
    // No read gives the allocator of another firmware.
    for device in rows {
        assert_eq!(dma_allocator("4.92", STORAGE_BUS, device), None, "{device}");
    }
    for row in STORAGE_DMA_ALLOCATORS {
        assert_eq!(
            row.firmware, STORAGE_PAIR_DMA_ALLOCATOR.firmware,
            "device {}: the second regions always take the allocator of one firmware",
            row.device
        );
    }
}
