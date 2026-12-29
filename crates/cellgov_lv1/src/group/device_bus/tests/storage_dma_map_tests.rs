use super::super::{DeviceBusChange, DmaMapping, DmaRegion, StorageDeviceOpen};
use super::*;
use crate::answer::HypercallAnswer;
use crate::group::memory::region::MemoryRegion;
use cellgov_event::UnitId;
use cellgov_mem::{DmaWindow, DmaWindowChange};
use cellgov_ps3_abi::lv1::call::MAP_DEVICE_DMA_REGION;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's wrapper
/// [OFW-4.93 lv2_kernel a:0x800000000007D6B4].
const KERNEL_SC: u64 = 0x8000_0000_0007_D6B4;

/// The r5 of the kernel's storage device open
/// [OFW-4.93 lv2_kernel a:0x80000000000ac0fc]
/// [OFW-4.93 lv2_kernel a:0x80000000000ac118].
const KERNEL_OPEN_R5: u64 = 0x8000_0000_0000_0000;

/// The flags that the kernel's wrapper builds from a flags word of 0
/// [OFW-4.93 lv2_kernel a:0x800000000007d50c-0x800000000007d5bc].
const KERNEL_FLAGS: u64 = 0xE000_0000_0000_0000;

/// The Blu-ray drive, storage device 2.
const DRIVE: u64 = 2;

/// The disk, storage device 3.
const DISK: u64 = 3;

/// The storage device that holds the flash volumes, device 4.
const FLASH: u64 = 4;

const DEVICES: [u64; 3] = [DRIVE, DISK, FLASH];

/// The first region of `size` bytes of storage device `device`, with
/// pages of 64 KB. The 4.93 kernel boot's call for device 4 has 64 KB.
fn first_region(device: u64, size: u64) -> DmaRegion {
    DmaRegion {
        bus: STORAGE_BUS,
        device,
        address: 0xC000_0000,
        size,
        page_shift: 16,
    }
}

/// The 4.93 kernel boot's call for device 4, one 64 KB page of the real
/// mode region, for storage device `device`.
fn first_mapping(device: u64) -> DmaMapping {
    DmaMapping {
        bus: STORAGE_BUS,
        device,
        bus_address: 0xC000_0000,
        lpar_address: 0x9A_0000,
        length: 0x1_0000,
    }
}

fn call(m: DmaMapping, flags: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..6].copy_from_slice(&[
        m.bus,
        m.device,
        m.lpar_address,
        m.bus_address,
        m.length,
        flags,
    ]);
    HypercallRequest {
        unit: UnitId::new(1),
        number: MAP_DEVICE_DMA_REGION,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(59_595),
        time_base: 0,
    }
}

/// The call of [`first_mapping`] with the fields that `change` sets.
fn first_call(device: u64, change: impl FnOnce(&mut DmaMapping)) -> HypercallRequest {
    let mut m = first_mapping(device);
    change(&mut m);
    call(m, KERNEL_FLAGS)
}

fn opened(device: u64) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    state.apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
        device,
        r5: KERNEL_OPEN_R5,
    }));
    state
}

/// The device of `region` open with that region.
fn holding(region: DmaRegion) -> DeviceBusState {
    let mut state = opened(region.device);
    state.apply(DeviceBusChange::DmaRegionAllocated(region));
    state
}

fn map(state: &DeviceBusState, request: &HypercallRequest) -> HypercallDisposition {
    super::super::dma_map::map_region(request, Some("4.93"), state, &MemoryState::default())
}

/// The bus address of page `index` of [`holding_mapped_pages`].
fn page_address(index: u64) -> u64 {
    0xC000_0000 + index * 0x1_0000
}

/// The mapping of page `index` of [`holding_mapped_pages`].
fn page(device: u64, index: u64) -> DmaMapping {
    DmaMapping {
        bus_address: page_address(index),
        ..first_mapping(device)
    }
}

/// Device `device` with one region of 64 pages of 64 KB, whose first
/// `count` pages each have a mapping of the kernel's memory page.
fn holding_mapped_pages(device: u64, count: u64) -> DeviceBusState {
    let mut state = holding(first_region(device, 0x40_0000));
    for index in 0..count {
        state.apply(DeviceBusChange::DmaRegionMapped(page(device, index)));
    }
    state
}

#[test]
fn a_map_for_a_storage_device_carries_one_mapping_and_one_window_at_the_call_address() {
    // Each device has a table of 64 entries. lv1's own entries, 2 for the
    // drive and 4 for device 4, leave the last one free at 61 and 59
    // mappings [OFW-4.93 lv1 a:0x25820C-0x258270]
    // [OFW-4.93 lv1 a:0x255638-0x255644]
    // [OFW-4.93 lv1 a:0x2AC3AC-0x2AC3C4]. A mapping of bus 1 or of the
    // other storage device takes no entry of the table.
    //
    // Facts: `topic:lv1.device_bus.dma_of_storage_device_2`.
    //
    // Each row gives the device, its count of mappings, and whether bus 1
    // and the other storage device hold mappings.
    let cases = [
        (DRIVE, 0, false),
        (DRIVE, 0, true),
        (DRIVE, 3, false),
        (DRIVE, 61, false),
        (DRIVE, 61, true),
        (DISK, 0, false),
        (DISK, 59, true),
        (FLASH, 0, false),
        (FLASH, 0, true),
        (FLASH, 1, false),
        (FLASH, 59, false),
        (FLASH, 59, true),
    ];
    for (device, count, beside) in cases {
        let mut state = holding_mapped_pages(device, count);
        if beside {
            // The console holds this page mapped for device 1 of bus 1, in
            // the capture `lv1_device_dma_mappings`.
            state.apply(DeviceBusChange::DmaRegionMapped(DmaMapping {
                bus: 1,
                device: 1,
                bus_address: 0xC080_0000,
                ..first_mapping(device)
            }));
            let other = if device == DRIVE { FLASH } else { DRIVE };
            for index in 0..4 {
                state.apply(DeviceBusChange::DmaRegionMapped(page(other, index)));
            }
        }
        let mapping = page(device, count);
        let mut expected = HypercallAnswer::lv1_status(0, [0; 7]);
        expected.push_change(DeviceBusChange::DmaRegionMapped(mapping));
        expected.dma_windows.push(DmaWindowChange::Map(DmaWindow {
            bus: 4,
            device,
            bus_address: page_address(count),
            real: 0x9A_0000,
            length: 0x1_0000,
        }));
        assert_eq!(
            map(&state, &call(mapping, KERNEL_FLAGS)),
            HypercallDisposition::Answered(expected),
            "device {device}, {count} mappings, {beside}"
        );
    }
}

#[test]
fn each_failed_check_of_a_bus_4_map_gets_its_status_and_no_change() {
    // The checks run in this order:
    // 1. the lookup [OFW-4.93 lv1 a:0x2364E8-0x236508];
    // 2. the open slot [OFW-4.93 lv1 a:0x23650C-0x236538];
    // 3. the region [OFW-4.93 lv1 a:0x227290-0x2272B8];
    // 4. the length [OFW-4.93 lv1 a:0x2272BC-0x2272CC];
    // 5. the range [OFW-4.93 lv1 a:0x2272D0-0x2272E4];
    // 6. the pages [OFW-4.93 lv1 a:0x22732C-0x227358];
    // 7. the map of the memory.
    //
    // A page above the page of its memory fails the first map of the drive
    // or of the disk, which returns that failure and makes no second map
    // [OFW-4.93 lv1 a:0x2580E0-0x2580F4]. r3 then marks no register
    // [OFW-4.93 lv1 a:0x2580A4-0x2580E0].
    // Facts: `lv1.device_bus.dma_map_of_storage_device_4.8`.
    let small_pages = MemoryRegion {
        lpar_address: 0x5000_0030_0000,
        size: 0x10_0000,
        page_size_exp: 12,
        unit_id: 0,
        counter: 5,
    };
    let mut memory = MemoryState::default();
    memory.create(small_pages);
    for device in DEVICES {
        let held = holding(first_region(device, 0x1_0000));
        let open = opened(device);
        let wide = holding(first_region(device, 0x2_0000));
        let mut mapped = holding(first_region(device, 0x1_0000));
        mapped.apply(DeviceBusChange::DmaRegionMapped(first_mapping(device)));
        let sibling = opened(if device == DISK { FLASH } else { DISK });
        let other_controller = if device == DRIVE { FLASH } else { DRIVE };
        let mut elsewhere = holding(first_region(other_controller, 0x1_0000));
        elsewhere.apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
            device,
            r5: KERNEL_OPEN_R5,
        }));
        let cases = [
            (&open, first_call(7, |_| {}), 0x0000_0002_FFFF_FFFA),
            (
                &open,
                first_call(u64::MAX - 1, |_| {}),
                0x0000_0002_FFFF_FFFA,
            ),
            (&sibling, first_call(device, |_| {}), 0x0000_0000_FFFF_FFF5),
            (&open, first_call(device, |_| {}), 0x0000_0008_FFFF_FFFA),
            (
                &elsewhere,
                first_call(device, |_| {}),
                0x0000_0008_FFFF_FFFA,
            ),
            (
                &held,
                first_call(device, |m| (m.bus_address, m.length) = (0xC001_0000, 0)),
                0x0000_0008_FFFF_FFFA,
            ),
            (
                &held,
                first_call(device, |m| m.bus_address = 0x9FFF_0000),
                0x0000_0008_FFFF_FFFA,
            ),
            (
                &held,
                first_call(device, |m| m.length = 0),
                0x0000_0010_FFFF_FFEF,
            ),
            (
                &held,
                first_call(device, |m| {
                    (m.bus_address, m.length) = (0xC000_1000, 0x1_0001);
                }),
                0x0000_0010_FFFF_FFEF,
            ),
            (
                &held,
                first_call(device, |m| m.bus_address = 0xC000_1000),
                0x0000_0008_FFFF_FFF7,
            ),
            (&mapped, first_call(device, |_| {}), 0x0000_0008_FFFF_FFF7),
            (
                &wide,
                first_call(device, |m| m.bus_address = 0xC000_1000),
                0x0000_0008_FFFF_FFEF,
            ),
            (
                &held,
                first_call(device, |m| m.lpar_address = 0x9A_1000),
                0x0000_0004_FFFF_FFEF,
            ),
            (
                &held,
                first_call(device, |m| m.length = 0x1000),
                0x0000_0010_FFFF_FFEF,
            ),
            (
                &held,
                first_call(device, |m| m.lpar_address = small_pages.lpar_address),
                0x0000_0000_FFFF_FFEF,
            ),
        ];
        assert_eq!(cases.len(), 15);
        for (state, call, r3) in cases {
            assert_eq!(
                super::super::dma_map::map_region(&call, Some("4.93"), state, &memory),
                HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7])),
                "{:X?}",
                call.inputs
            );
        }
    }
}

#[test]
fn a_bus_4_map_whose_answer_no_read_gives_is_a_refusal() {
    let mut cases = Vec::new();
    for (device, count) in [(DRIVE, 62), (DISK, 60), (FLASH, 60)] {
        cases.push((
            holding_mapped_pages(device, count),
            call(page(device, count), KERNEL_FLAGS),
            FULL_MAPPING_TABLE,
        ));
        for bus_address in [0xA000_0000, 0xBFFF_FFFF] {
            cases.push((
                holding(first_region(device, 0x1_0000)),
                first_call(device, |m| m.bus_address = bus_address),
                LV1_STORAGE_REGION,
            ));
        }
    }
    for device in [0, 1, 5, 6, u64::MAX] {
        cases.push((
            holding(first_region(device, 0x1_0000)),
            first_call(device, |_| {}),
            OTHER_STORAGE_DEVICE,
        ));
    }
    // The disk and device 4 share lv1's lists and its table of 64 mappings.
    for (device, holder) in [(DISK, FLASH), (FLASH, DISK)] {
        let mut state = holding_mapped_pages(holder, 30);
        state.apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
            device,
            r5: KERNEL_OPEN_R5,
        }));
        cases.push((
            state.clone(),
            call(page(device, 63), KERNEL_FLAGS),
            OTHER_DISK_DEVICE,
        ));
        state.apply(DeviceBusChange::DmaRegionAllocated(DmaRegion {
            address: page_address(64),
            ..first_region(device, 0x40_0000)
        }));
        for index in 64..94 {
            state.apply(DeviceBusChange::DmaRegionMapped(page(device, index)));
        }
        cases.push((
            state,
            call(page(device, 94), KERNEL_FLAGS),
            FULL_MAPPING_TABLE,
        ));
    }
    assert_eq!(cases.len(), 18);
    for (state, call, refusal) in cases {
        assert_eq!(
            map(&state, &call),
            refusal.refusal(&call),
            "{:X?}",
            call.inputs
        );
    }
}
