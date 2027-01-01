//! The DMA mappings of a transfer's buffer, and the calls that would take
//! them from a request that waits.

use cellgov_ps3_abi::lv1::call::{CLOSE_DEVICE, UNMAP_DEVICE_DMA_REGION};

use super::*;
use crate::answer::unmodelled;
use crate::{allocated_storage, real_mode_size, ALLOCATED_STORAGE_BASE};

const BUS_ADDRESS: u64 = 0xC000_0000;
const OTHER_BUS_ADDRESS: u64 = 0xD000_0000;

/// The mapping that [`opened`] makes.
const FIRST: DmaMapping = DmaMapping {
    bus: STORAGE_BUS_ID,
    device: FLASH_DEVICE_ID,
    bus_address: BUS_ADDRESS,
    lpar_address: BUFFER_ADDRESS,
    length: MAPPED_BYTES,
};

fn beside(device: u64, lpar_address: u64, length: u64) -> DmaMapping {
    DmaMapping {
        device,
        bus_address: OTHER_BUS_ADDRESS,
        lpar_address,
        length,
        ..FIRST
    }
}

fn map(hv: &mut Hypervisor, mapping: DmaMapping) {
    hv.apply_change_unchecked(DeviceBusChange::DmaRegionMapped(mapping).into());
}

/// A waiting request of the disk for a buffer of `count` sectors at the real
/// address `buffer`.
fn held(kind: StorageRequestKind, tag: u8, buffer: u64, count: u64) -> StorageRequest {
    StorageRequest {
        kind,
        device: FLASH_DEVICE_ID,
        tag,
        region: 2,
        start: 0,
        count,
        flags: 4,
        buffer,
        due: GuestTicks::new(TICK + u64::from(tag)),
        completion: None,
        caller: UnitId::new(1),
        pc: KERNEL_READ_SC,
    }
}

#[test]
fn a_transfer_needs_each_mapping_of_its_first_byte_to_hold_the_whole_buffer() {
    // lv1 takes one mapping of the first byte, and compares its length
    // [OFW-4.93 lv1 a:0x225B30-0x225B60] [OFW-4.93 lv1 a:0x26A3F0-0x26A3FC].
    // Each row: a mapping beside the first one, and whether the read of one
    // sector starts.
    let rows = [
        (beside(3, BUFFER_ADDRESS, 256), false),
        (beside(4, BUFFER_ADDRESS, 256), false),
        (beside(3, BUFFER_ADDRESS - 256, 767), false),
        (beside(3, BUFFER_ADDRESS - 256, 768), true),
        (beside(3, BUFFER_ADDRESS - 256, 256), true),
        (beside(3, BUFFER_ADDRESS + 256, 128), true),
        // The drive has a DMA device of its own.
        (beside(2, BUFFER_ADDRESS, 256), true),
    ];
    for (second, starts) in rows {
        let mut hv = opened();
        map(&mut hv, second);
        let request = call(STORAGE_READ, TICK, &KERNEL_READ);
        let answer = hv.dispatch_with(&request, &memory());
        if starts {
            assert_eq!(registers(answer), [0, 0, 0], "{second:x?}");
        } else {
            let refused = HypercallDisposition::Refused(refusal(UNMAPPED_BUFFER));
            assert_eq!(answer, refused, "{second:x?}");
        }
    }
}

#[test]
fn an_unmap_that_takes_the_buffer_of_a_waiting_request_is_a_refusal() {
    let read = held(StorageRequestKind::Read, 0, BUFFER_ADDRESS, 1);
    let behind = held(StorageRequestKind::Read, 1, BUFFER_ADDRESS, 1);
    let queued = held(StorageRequestKind::Write, 1, BUFFER_ADDRESS + 0x800, 2);
    let elsewhere = held(StorageRequestKind::Read, 0, BUFFER_ADDRESS + 0x4000, 1);
    let allocated = held(
        StorageRequestKind::Read,
        0,
        ALLOCATED_STORAGE_BASE + 0x200,
        1,
    );
    let released = StorageRequest {
        buffer: ALLOCATED_STORAGE_BASE + REGION_BYTES,
        ..allocated
    };
    let past_real_mode = StorageRequest {
        buffer: real_mode_size("4.93").expect("the 4.93 real mode size"),
        ..allocated
    };
    let ata = StorageRequestKind::Ata {
        block: 0x1_8000,
        data_address: BUFFER_ADDRESS,
    };
    let identify = held(ata, 0, BUFFER_ADDRESS + 0xE00, 0);
    let identify_behind = held(ata, 1, BUFFER_ADDRESS + 0xE00, 0);
    let identify_allocated = held(
        StorageRequestKind::Ata {
            block: 0x1_8000,
            data_address: REGION_ADDRESS + 0x200,
        },
        0,
        ALLOCATED_STORAGE_BASE + 0x200,
        0,
    );
    let flush = held(StorageRequestKind::Flush, 0, 0, 0);
    let completed = StorageRequest {
        completion: Some(0),
        ..read
    };
    let far = beside(4, BUFFER_ADDRESS + 0x4000, MAPPED_BYTES);
    let in_region = beside(4, REGION_ADDRESS, MAPPED_BYTES);
    let twice = beside(3, BUFFER_ADDRESS, 512);
    let short = beside(3, BUFFER_ADDRESS, 511);
    let drive = beside(2, BUFFER_ADDRESS, MAPPED_BYTES);
    // Each row: the requests that the disk holds, a mapping beside the first
    // one, the mapping to unmap, and whether the call unmaps it.
    let rows: [(&[StorageRequest], DmaMapping, DmaMapping, bool); 20] = [
        (&[read], far, FIRST, false),
        (&[completed, queued], far, FIRST, false),
        (&[elsewhere, queued], far, far, false),
        (&[identify], far, FIRST, false),
        (&[identify_allocated], in_region, in_region, false),
        (&[elsewhere, identify_behind], short, FIRST, false),
        (&[allocated], in_region, in_region, false),
        (&[allocated], in_region, FIRST, true),
        // No region holds the buffer now.
        (&[released], far, FIRST, false),
        (&[past_real_mode], far, FIRST, false),
        (&[elsewhere], far, FIRST, true),
        (&[completed], far, FIRST, true),
        (&[flush], far, FIRST, true),
        // The running request has the bus address of one of the two mappings.
        (&[read], twice, FIRST, false),
        (&[read], twice, twice, false),
        (&[elsewhere, behind], twice, FIRST, true),
        (&[elsewhere, behind], short, FIRST, false),
        (&[elsewhere, behind], short, short, true),
        (&[read], drive, drive, true),
        (&[], far, FIRST, true),
    ];
    for (row, (requests, beside, unmapped, answers)) in rows.into_iter().enumerate() {
        let mut hv = opened();
        map(&mut hv, beside);
        for &request in requests {
            hv.apply_change_unchecked(StorageChange::DeviceRequested(request).into());
        }
        let memory = GuestMemory::from_regions(vec![allocated_storage()]).expect("the storage");
        let args = [
            STORAGE_BUS_ID,
            unmapped.device,
            unmapped.bus_address,
            unmapped.length,
        ];
        let request = call(UNMAP_DEVICE_DMA_REGION, TICK, &args);
        let mappings = hv.groups().device_bus().dma_mappings().count();
        let answer = hv.dispatch_with(&request, &memory);
        let left = hv.groups().device_bus().dma_mappings().count();
        if answers {
            assert_eq!(registers(answer), [0, 0, 0], "row {row}");
            assert_eq!(left, mappings - 1, "row {row}");
        } else {
            let refused = HypercallRefusal::UnmodelledInput {
                number: UNMAP_DEVICE_DMA_REGION,
                unit: UnitId::new(1),
                pc: KERNEL_READ_SC,
                what: unmodelled("an unmap_device_dma_region for the disk or the flash device that unmaps the buffer of a request that the disk has not completed"),
            };
            assert_eq!(answer, HypercallDisposition::Refused(refused), "row {row}");
            assert_eq!(left, mappings, "row {row}");
        }
    }
}

#[test]
fn a_queued_request_whose_buffer_a_short_mapping_holds_at_its_start_is_a_refusal() {
    // The start of the transfer makes the lookup
    // [OFW-4.93 lv1 a:0x266054-0x266074] [OFW-4.93 lv1 a:0x2664A0-0x2664C0].
    let what = "a queued storage request whose buffer the DMA mappings of the disk do not hold in full when the disk starts it";
    let refused = Some(refusal(UnmodelledError::new(what)));
    // Each row: the mapping that the partition makes while the second read
    // waits, and the refusal.
    let rows = [
        (beside(3, BUFFER_ADDRESS, 511), refused),
        (beside(3, BUFFER_ADDRESS, 512), None),
        (beside(2, BUFFER_ADDRESS, 511), None),
    ];
    for (second, expected) in rows {
        let mut hv = opened();
        for tag in 0..2 {
            assert_eq!(registers(read_at(&mut hv, TICK, &KERNEL_READ)), [0, tag, 0]);
        }
        map(&mut hv, second);
        let before = hv.groups().clone();
        let completed = complete(&mut hv, TICK + REQUEST_TIME.raw());
        assert_eq!(completed.err(), expected, "{second:x?}");
        assert_eq!(hv.groups() == &before, expected.is_some(), "{second:x?}");
    }
}

#[test]
fn a_close_that_would_leave_the_requests_of_a_storage_device_is_a_refusal() {
    // The close of a device cancels the requests in the table of that device
    // [OFW-4.93 lv1 a:0x2561B4-0x256274] [OFW-4.93 lv1 a:0x26DE68-0x26DEE8].
    for device in 0..5 {
        let mut hv = opened();
        let read = held(StorageRequestKind::Read, 0, BUFFER_ADDRESS, 1);
        let read = StorageRequest { device, ..read };
        hv.apply_change_unchecked(StorageChange::DeviceRequested(read).into());
        let before = hv.groups().clone();
        let request = call(CLOSE_DEVICE, TICK, &[STORAGE_BUS_ID, device]);
        let answer = hv.dispatch_with(&request, &memory());
        let refused = HypercallRefusal::UnmodelledInput {
            number: CLOSE_DEVICE,
            unit: UnitId::new(1),
            pc: KERNEL_READ_SC,
            what: unmodelled("a close of a device of buses 1 to 3 other than devices 0, 1 and 2 of bus 1, or of devices 0 to 6 of bus 4, which lv1 finds through unmodelled state"),
        };
        assert_eq!(
            answer,
            HypercallDisposition::Refused(refused),
            "device {device}"
        );
        assert_eq!(hv.groups(), &before, "device {device}");
    }
}
