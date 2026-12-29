use super::super::{DeviceBusChange, DmaMapping, DmaRegion, StorageDeviceOpen};
use super::*;
use crate::answer::HypercallAnswer;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{ALLOCATE_DEVICE_DMA_REGION, FREE_DEVICE_DMA_REGION};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's free wrapper
/// [OFW-4.93 lv2_kernel a:0x8000000000095764].
const KERNEL_SC: u64 = 0x8000_0000_0009_5764;

/// The r5 of the kernel's storage device open
/// [OFW-4.93 lv2_kernel a:0x80000000000ac0fc]
/// [OFW-4.93 lv2_kernel a:0x80000000000ac118].
const KERNEL_OPEN_R5: u64 = 0x8000_0000_0000_0000;

/// The Blu-ray drive, the disk, and the device of the flash volumes, which
/// wraps the disk.
const DEVICES: [u64; 3] = [2, 3, 4];

/// The first region of 64 KB of storage device `device`. The 4.93 kernel
/// boot's call for device 4 gets it.
fn first_region(device: u64) -> DmaRegion {
    DmaRegion {
        bus: STORAGE_BUS,
        device,
        address: 0xC000_0000,
        size: 0x1_0000,
        page_shift: 16,
    }
}

fn request(number: u64, registers: &[u64]) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..registers.len()].copy_from_slice(registers);
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(59_776),
        time_base: 0,
    }
}

fn free_call(device: u64, bus_address: u64) -> HypercallRequest {
    request(FREE_DEVICE_DMA_REGION, &[STORAGE_BUS, device, bus_address])
}

fn opened(device: u64) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    state.apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
        device,
        r5: KERNEL_OPEN_R5,
    }));
    state
}

/// Device `device` open with its [`first_region`].
fn holding(device: u64) -> DeviceBusState {
    let mut state = opened(device);
    state.apply(DeviceBusChange::DmaRegionAllocated(first_region(device)));
    state
}

/// A mapping at the start of [`first_region`] for device `device` of bus
/// `bus`.
fn first_page(bus: u64, device: u64) -> DeviceBusChange {
    DeviceBusChange::DmaRegionMapped(DmaMapping {
        bus,
        device,
        bus_address: 0xC000_0000,
        lpar_address: 0x9A_0000,
        length: 0x1_0000,
    })
}

fn free(state: &DeviceBusState, call: &HypercallRequest) -> HypercallDisposition {
    super::super::dma_free::free_region(call, Some("4.93"), state)
}

#[test]
fn a_free_for_a_storage_device_frees_its_region_and_the_next_allocate_gets_the_address_again() {
    for (device, beside) in [(2, 4), (3, 2), (4, 2)] {
        let region = first_region(device);
        let mut state = holding(device);
        // The other storage device keeps its region at the same bus
        // address, and its mapping and that of bus 1 do not stop the free.
        state.apply(DeviceBusChange::DmaRegionAllocated(first_region(beside)));
        state.apply(first_page(STORAGE_BUS, beside));
        state.apply(first_page(1, 1));
        let mut expected = HypercallAnswer::lv1_status(0, [0; 7]);
        expected.push_change(DeviceBusChange::DmaRegionFreed(region));
        assert_eq!(
            free(&state, &free_call(device, 0xC000_0000)),
            HypercallDisposition::Answered(expected),
            "{device}"
        );
        state.apply(DeviceBusChange::DmaRegionFreed(region));
        assert_eq!(
            state.dma_regions().collect::<Vec<_>>(),
            [first_region(beside)]
        );

        // The free of the block's only region gives back its segment
        // [OFW-4.93 lv1 a:0x22AC18-0x22AC3C], and the pick takes the first
        // free segment in ascending order
        // [OFW-4.93 lv1 a:0x2D9634-0x2D96A8].
        let again = request(
            ALLOCATE_DEVICE_DMA_REGION,
            &[region.bus, device, region.size, region.page_shift, 0],
        );
        let mut expected = HypercallAnswer::lv1_status(0, [0xC000_0000, 0, 0, 0, 0, 0, 0]);
        expected.push_change(DeviceBusChange::DmaRegionAllocated(region));
        assert_eq!(
            super::super::dma_region::allocate_region(&again, Some("4.93"), &state),
            HypercallDisposition::Answered(expected),
            "{device}"
        );
    }
}

#[test]
fn each_failed_check_of_a_bus_4_free_gets_its_status_and_no_change() {
    // The checks run in this order:
    // 1. the device lookup [OFW-4.93 lv1 a:0x2364E8-0x236508];
    // 2. the open slot [OFW-4.93 lv1 a:0x23650C-0x236538];
    // 3. the region [OFW-4.93 lv1 a:0x2263BC-0x2263C8];
    // 4. its first byte [OFW-4.93 lv1 a:0x2262AC-0x2262B4];
    // 5. its mappings [OFW-4.93 lv1 a:0x2276B8-0x2276C4].
    for device in DEVICES {
        let (open, held) = (opened(device), holding(device));
        let mut mapped = holding(device);
        mapped.apply(first_page(STORAGE_BUS, device));
        let sibling = opened(if device == 3 { 4 } else { 3 });
        let mut elsewhere = holding(if device == 2 { 4 } else { 2 });
        elsewhere.apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
            device,
            r5: KERNEL_OPEN_R5,
        }));
        let of = |bus_address| free_call(device, bus_address);
        let cases = [
            (&held, free_call(7, 0xC000_0000), 0x0000_0002_FFFF_FFFA),
            (
                &held,
                free_call(u64::MAX - 1, 0xC000_0000),
                0x0000_0002_FFFF_FFFA,
            ),
            (&sibling, of(0xA000_0000), 0x0000_0000_FFFF_FFF5),
            (&open, of(0xC000_0000), 0x0000_0004_FFFF_FFFA),
            (&elsewhere, of(0xC000_0000), 0x0000_0004_FFFF_FFFA),
            (&held, of(0xC001_0000), 0x0000_0004_FFFF_FFFA),
            (&held, of(0x9FFF_FFFF), 0x0000_0004_FFFF_FFFA),
            (&mapped, of(0xC000_0001), 0x0000_0004_FFFF_FFEF),
            (&mapped, of(0xC000_0000), 0x0000_0004_FFFF_FFF7),
        ];
        assert_eq!(cases.len(), 9);
        for (state, call, r3) in cases {
            assert_eq!(
                free(state, &call),
                HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7])),
                "{:X?}",
                call.inputs
            );
        }
    }
}

#[test]
fn a_bus_4_free_whose_answer_no_read_gives_is_a_refusal() {
    let mut cases = Vec::new();
    for device in DEVICES {
        cases.push((device, 0xA000_0000, LV1_STORAGE_REGION));
        cases.push((device, 0xBFFF_FFFF, LV1_STORAGE_REGION));
    }
    for device in [0, 1, 5, 6, u64::MAX] {
        cases.push((device, 0xC000_0000, OTHER_STORAGE_DEVICE));
    }
    assert_eq!(cases.len(), 11);
    let mut cases: Vec<_> = (cases.into_iter())
        .map(|(device, bus_address, refusal)| (holding(device), device, bus_address, refusal))
        .collect();
    // The disk and device 4 share lv1's lists. The last byte of the other
    // device's region is in it too.
    for (device, holder) in [(3, 4), (4, 3)] {
        for bus_address in [0xC000_0000, 0xC000_FFFF] {
            let mut state = holding(holder);
            state.apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
                device,
                r5: KERNEL_OPEN_R5,
            }));
            cases.push((state, device, bus_address, OTHER_DISK_DEVICE));
        }
    }
    for (state, device, bus_address, refusal) in cases {
        let call = free_call(device, bus_address);
        assert_eq!(
            free(&state, &call),
            refusal.refusal(&call),
            "{:X?}",
            call.inputs
        );
    }
}
