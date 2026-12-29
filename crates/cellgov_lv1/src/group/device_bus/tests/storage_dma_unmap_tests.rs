use super::super::{DeviceBusChange, DmaMapping, DmaRegion, StorageDeviceOpen};
use super::*;
use crate::answer::HypercallAnswer;
use crate::group::memory::region::MemoryState;
use cellgov_event::UnitId;
use cellgov_mem::DmaWindowChange;
use cellgov_ps3_abi::lv1::call::{MAP_DEVICE_DMA_REGION, UNMAP_DEVICE_DMA_REGION};
use cellgov_time::GuestTicks;

/// The first `sc` of the 4.93 kernel's unmap wrapper
/// [OFW-4.93 lv2_kernel a:0x800000000007d478].
const KERNEL_SC: u64 = 0x8000_0000_0007_D478;

/// The r5 of the kernel's storage device open
/// [OFW-4.93 lv2_kernel a:0x80000000000ac0fc]
/// [OFW-4.93 lv2_kernel a:0x80000000000ac118].
const KERNEL_OPEN_R5: u64 = 0x8000_0000_0000_0000;

/// The flags that the kernel's map wrapper builds from a flags word of 0
/// [OFW-4.93 lv2_kernel a:0x800000000007d50c-0x800000000007d5bc].
const KERNEL_FLAGS: u64 = 0xE000_0000_0000_0000;

/// The Blu-ray drive, the disk, and the device of the flash volumes, which
/// wraps the disk.
const DEVICES: [u64; 3] = [2, 3, 4];

/// The mapping of the 4.93 kernel boot's call for device 4, for storage
/// device `device`.
fn first_mapping(device: u64) -> DmaMapping {
    DmaMapping {
        bus: STORAGE_BUS,
        device,
        bus_address: 0xC000_0000,
        lpar_address: 0x9A_0000,
        length: 0x1_0000,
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

fn unmap_call(device: u64, bus_address: u64, length: u64) -> HypercallRequest {
    request(
        UNMAP_DEVICE_DMA_REGION,
        &[STORAGE_BUS, device, bus_address, length],
    )
}

fn opened(device: u64) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    state.apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
        device,
        r5: KERNEL_OPEN_R5,
    }));
    state
}

/// Device `device` open with a region of 64 KB, which is mapped when
/// `mapped` is set.
fn holding(device: u64, mapped: bool) -> DeviceBusState {
    let mut state = opened(device);
    let mapping = first_mapping(device);
    state.apply(DeviceBusChange::DmaRegionAllocated(DmaRegion {
        bus: STORAGE_BUS,
        device,
        address: mapping.bus_address,
        size: mapping.length,
        page_shift: 16,
    }));
    if mapped {
        state.apply(DeviceBusChange::DmaRegionMapped(mapping));
    }
    state
}

fn unmap(state: &DeviceBusState, call: &HypercallRequest) -> HypercallDisposition {
    super::super::dma_unmap::unmap_region(call, Some("4.93"), state, &|_| false)
}

#[test]
fn an_unmap_for_a_storage_device_removes_its_mapping_and_window_and_the_range_maps_again() {
    for (device, beside) in [(2, 4), (3, 2), (4, 2)] {
        let m = first_mapping(device);
        let mut state = holding(device, true);
        // The pages of bus 1 and of the other storage device at the same
        // bus address stay.
        let bus_1 = DmaMapping {
            bus: 1,
            device: 1,
            ..m
        };
        let other = first_mapping(beside);
        state.apply(DeviceBusChange::DmaRegionMapped(bus_1));
        state.apply(DeviceBusChange::DmaRegionMapped(other));
        let mut expected = HypercallAnswer::lv1_status(0, [0; 7]);
        expected.push_change(DeviceBusChange::DmaRegionUnmapped(m));
        expected.dma_windows.push(DmaWindowChange::Unmap {
            bus: 4,
            device,
            bus_address: 0xC000_0000,
            length: 0x1_0000,
        });
        assert_eq!(
            unmap(&state, &unmap_call(device, 0xC000_0000, 0x1_0000)),
            HypercallDisposition::Answered(expected),
            "{device}"
        );
        state.apply(DeviceBusChange::DmaRegionUnmapped(m));
        assert_eq!(state.dma_mappings().collect::<Vec<_>>(), [bus_1, other]);

        let again = request(
            MAP_DEVICE_DMA_REGION,
            &[
                m.bus,
                m.device,
                m.lpar_address,
                m.bus_address,
                m.length,
                KERNEL_FLAGS,
            ],
        );
        let HypercallDisposition::Answered(answer) = super::super::dma_map::map_region(
            &again,
            Some("4.93"),
            &state,
            &MemoryState::default(),
        ) else {
            panic!("the second map for device {device} is not answered");
        };
        assert_eq!(answer.r3, 0, "{device}");
    }
}

#[test]
fn each_failed_check_of_a_bus_4_unmap_gets_its_status_and_no_change() {
    // The checks run in this order:
    // 1. the lookup [OFW-4.93 lv1 a:0x2364E8-0x236508];
    // 2. the open slot [OFW-4.93 lv1 a:0x23650C-0x236538];
    // 3. the mapping [OFW-4.93 lv1 a:0x226680-0x22668C];
    // 4. its first byte [OFW-4.93 lv1 a:0x22651C-0x226530];
    // 5. its length [OFW-4.93 lv1 a:0x226534-0x22653C].
    for device in DEVICES {
        let (region, mapped) = (holding(device, false), holding(device, true));
        let sibling = opened(if device == 3 { 4 } else { 3 });
        let mut elsewhere = holding(if device == 2 { 4 } else { 2 }, true);
        elsewhere.apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
            device,
            r5: KERNEL_OPEN_R5,
        }));
        let of = |bus_address, length| unmap_call(device, bus_address, length);
        let cases = [
            (
                &mapped,
                unmap_call(7, 0xC000_0000, 0x1_0000),
                0x0000_0002_FFFF_FFFA,
            ),
            (
                &mapped,
                unmap_call(u64::MAX - 1, 0xC000_0000, 0x1_0000),
                0x0000_0002_FFFF_FFFA,
            ),
            (&sibling, of(0xA000_0000, 0x1_0000), 0x0000_0000_FFFF_FFF5),
            (&region, of(0xC000_0000, 0x1_0000), 0x0000_0004_FFFF_FFFA),
            (&elsewhere, of(0xC000_0000, 0x1_0000), 0x0000_0004_FFFF_FFFA),
            (&mapped, of(0xC001_0000, 0x1_0000), 0x0000_0004_FFFF_FFFA),
            (&mapped, of(0x9FFF_FFFF, 0x1_0000), 0x0000_0004_FFFF_FFFA),
            (&mapped, of(0xC000_1000, 0), 0x0000_0004_FFFF_FFEF),
            (&mapped, of(0xC000_0000, 0x1000), 0x0000_0008_FFFF_FFEF),
        ];
        assert_eq!(cases.len(), 9);
        for (state, call, r3) in cases {
            assert_eq!(
                unmap(state, &call),
                HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7])),
                "{:X?}",
                call.inputs
            );
        }
    }
}

#[test]
fn a_bus_4_unmap_whose_answer_no_read_gives_is_a_refusal() {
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
        .map(|(device, bus_address, refusal)| (holding(device, true), device, bus_address, refusal))
        .collect();
    // The disk and device 4 share lv1's lists. The last byte of the other
    // device's mapping is in it too.
    for (device, holder) in [(3, 4), (4, 3)] {
        for bus_address in [0xC000_0000, 0xC000_FFFF] {
            let mut state = holding(holder, true);
            state.apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
                device,
                r5: KERNEL_OPEN_R5,
            }));
            cases.push((state, device, bus_address, OTHER_DISK_DEVICE));
        }
    }
    for (state, device, bus_address, refusal) in cases {
        let call = unmap_call(device, bus_address, 0x1_0000);
        assert_eq!(
            unmap(&state, &call),
            refusal.refusal(&call),
            "{:X?}",
            call.inputs
        );
    }
}
