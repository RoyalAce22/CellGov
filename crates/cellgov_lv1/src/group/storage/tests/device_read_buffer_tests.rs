//! The buffers that a read accepts, and the address that the disk writes.

use super::*;
use crate::{allocated_storage, ALLOCATED_STORAGE_BASE};

/// The offset of the buffer in the region, and so in the allocated storage.
const OFFSET: u64 = 0x200;

#[test]
fn a_read_takes_a_mapping_of_either_device_and_keeps_the_real_address_of_its_buffer() {
    let memory = GuestMemory::from_regions(vec![allocated_storage()]).expect("the storage");
    // Each row: the device of the mapping of the buffer in the region.
    for mapped in [FLASH_DEVICE_ID, DISK_DEVICE_ID] {
        let mut hv = opened();
        let mapping = DeviceBusChange::DmaRegionMapped(DmaMapping {
            bus: STORAGE_BUS_ID,
            device: mapped,
            bus_address: 0xD000_0000,
            lpar_address: REGION_ADDRESS,
            length: MAPPED_BYTES,
        });
        hv.apply_change_unchecked(mapping.into());
        let args = [FLASH_DEVICE_ID, 2, 0, 1, 4, REGION_ADDRESS + OFFSET];
        let request = call(STORAGE_READ, TICK, &args);
        let answer = registers(hv.dispatch_with(&request, &memory));
        assert_eq!(answer, [0, 0, 0], "{mapped}");
        let held = hv.groups().storage().disk_requests().next();
        let buffer = held.map(|read| read.buffer);
        assert_eq!(buffer, Some(ALLOCATED_STORAGE_BASE + OFFSET), "{mapped}");
    }
}
