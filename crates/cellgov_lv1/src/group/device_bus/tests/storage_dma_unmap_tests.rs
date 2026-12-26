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

/// The region that the 4.93 kernel boot's call for device 4 gets.
const KERNEL_REGION: DmaRegion = DmaRegion {
    bus: STORAGE_BUS,
    device: DMA_STORAGE_DEVICE,
    address: 0xC000_0000,
    size: 0x1_0000,
    page_shift: 16,
};

/// The mapping of the 4.93 kernel boot's call for device 4.
const KERNEL_MAPPING: DmaMapping = DmaMapping {
    bus: STORAGE_BUS,
    device: DMA_STORAGE_DEVICE,
    bus_address: 0xC000_0000,
    lpar_address: 0x9A_0000,
    length: 0x1_0000,
};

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

fn holding(mapping: Option<DmaMapping>) -> DeviceBusState {
    let mut state = opened(DMA_STORAGE_DEVICE);
    state.apply(DeviceBusChange::DmaRegionAllocated(KERNEL_REGION));
    if let Some(mapping) = mapping {
        state.apply(DeviceBusChange::DmaRegionMapped(mapping));
    }
    state
}

fn unmap(state: &DeviceBusState, call: &HypercallRequest) -> HypercallDisposition {
    super::super::dma_unmap::unmap_region(call, Some("4.93"), state)
}

#[test]
fn an_unmap_for_device_4_removes_its_mapping_and_window_and_the_range_maps_again() {
    let mut state = holding(Some(KERNEL_MAPPING));
    // A page of bus 1 at the same bus address stays.
    let bus_1 = DmaMapping {
        bus: 1,
        device: 1,
        ..KERNEL_MAPPING
    };
    state.apply(DeviceBusChange::DmaRegionMapped(bus_1));
    let mut expected = HypercallAnswer::lv1_status(0, [0; 7]);
    expected.push_change(DeviceBusChange::DmaRegionUnmapped(KERNEL_MAPPING));
    expected.dma_windows.push(DmaWindowChange::Unmap {
        bus: 4,
        device: 4,
        bus_address: 0xC000_0000,
        length: 0x1_0000,
    });
    assert_eq!(
        unmap(
            &state,
            &unmap_call(DMA_STORAGE_DEVICE, 0xC000_0000, 0x1_0000)
        ),
        HypercallDisposition::Answered(expected)
    );
    state.apply(DeviceBusChange::DmaRegionUnmapped(KERNEL_MAPPING));
    assert_eq!(state.dma_mappings().collect::<Vec<_>>(), [bus_1]);

    let m = KERNEL_MAPPING;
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
    let HypercallDisposition::Answered(answer) =
        super::super::dma_map::map_region(&again, Some("4.93"), &state, &MemoryState::default())
    else {
        panic!("the second map is not answered");
    };
    assert_eq!(answer.r3, 0);
}

#[test]
fn each_failed_check_of_a_bus_4_unmap_gets_its_status_and_no_change() {
    // The checks run in this order:
    // 1. the lookup [OFW-4.93 lv1 a:0x2364E8-0x236508];
    // 2. the open slot [OFW-4.93 lv1 a:0x23650C-0x236538];
    // 3. the mapping [OFW-4.93 lv1 a:0x226680-0x22668C];
    // 4. its first byte [OFW-4.93 lv1 a:0x22651C-0x226530];
    // 5. its length [OFW-4.93 lv1 a:0x226534-0x22653C].
    let mapped = holding(Some(KERNEL_MAPPING));
    let region = holding(None);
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
        (
            &opened(3),
            unmap_call(4, 0xA000_0000, 0x1_0000),
            0x0000_0000_FFFF_FFF5,
        ),
        (
            &region,
            unmap_call(4, 0xC000_0000, 0x1_0000),
            0x0000_0004_FFFF_FFFA,
        ),
        (
            &mapped,
            unmap_call(4, 0xC001_0000, 0x1_0000),
            0x0000_0004_FFFF_FFFA,
        ),
        (
            &mapped,
            unmap_call(4, 0x9FFF_FFFF, 0x1_0000),
            0x0000_0004_FFFF_FFFA,
        ),
        (
            &mapped,
            unmap_call(4, 0xC000_1000, 0),
            0x0000_0004_FFFF_FFEF,
        ),
        (
            &mapped,
            unmap_call(4, 0xC000_0000, 0x1000),
            0x0000_0008_FFFF_FFEF,
        ),
    ];
    assert_eq!(cases.len(), 8);
    for (state, call, r3) in cases {
        assert_eq!(
            unmap(state, &call),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7])),
            "{:X?}",
            call.inputs
        );
    }
}

#[test]
fn a_bus_4_unmap_whose_answer_no_read_gives_is_a_refusal() {
    let mapped = holding(Some(KERNEL_MAPPING));
    let mut cases = vec![
        (unmap_call(4, 0xA000_0000, 0x1_0000), LV1_STORAGE_REGION),
        (unmap_call(4, 0xBFFF_FFFF, 0x1_0000), LV1_STORAGE_REGION),
    ];
    for device in [0, 1, 2, 3, 5, 6, u64::MAX] {
        cases.push((
            unmap_call(device, 0xC000_0000, 0x1_0000),
            OTHER_STORAGE_DEVICE,
        ));
    }
    assert_eq!(cases.len(), 9);
    for (call, refusal) in cases {
        assert_eq!(
            unmap(&mapped, &call),
            refusal.refusal(&call),
            "{:X?}",
            call.inputs
        );
    }
}
