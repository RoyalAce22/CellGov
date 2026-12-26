use super::*;
use crate::lv1::device_bus::{dma_allocator, DMA_REGION_HANDLERS, DMA_SEGMENT_SHIFT};
use crate::lv1::storage_registration::registration;

/// The device id of the disk that device 4 wraps.
const DISK: u64 = 3;

/// The number of the disk's controller: the port of a storage device is
/// 2 x controller + target, and controller 1 has only target 0
/// [OFW-4.93 lv1 a:0x26DBEC-0x26DC04] [OFW-4.93 lv1 a:0x287BC8-0x287BF4].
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
    // Controller 1 is slot 2 of the system bus object, whose pool has the
    // word 11 [OFW-4.93 lv1 a:0x262B78-0x262B9C]
    // [OFW-4.93 lv1 a:0x3A99D8-0x3A99F8]. The word 11 gives the pool base 3
    // x 2^32 [OFW-4.93 lv1 a:0x3A9854-0x3A985C] and a first range 1 GB above it
    // [OFW-4.93 lv1 a:0x22CE2C-0x22CE40].
    assert_eq!(disk_controller(), 1);
    let base = 3 << 32;
    assert_eq!(STORAGE_DMA_ALLOCATOR.pool_base, base);
    assert_eq!(STORAGE_DMA_ALLOCATOR.range_base, base + (1 << 30));
}

#[test]
fn the_first_segment_of_the_storage_allocator_has_bus_address_0xc0000000() {
    let first = STORAGE_DMA_ALLOCATOR.segments().start << DMA_SEGMENT_SHIFT;
    assert_eq!(STORAGE_DMA_ALLOCATOR.bus_address(first), 0xC000_0000);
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
}
