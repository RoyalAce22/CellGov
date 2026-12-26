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

/// The region that the 4.93 kernel boot's call for device 4 gets.
const KERNEL_REGION: DmaRegion = DmaRegion {
    bus: STORAGE_BUS,
    device: DMA_STORAGE_DEVICE,
    address: 0xC000_0000,
    size: 0x1_0000,
    page_shift: 16,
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

fn holding(region: DmaRegion) -> DeviceBusState {
    let mut state = opened(DMA_STORAGE_DEVICE);
    state.apply(DeviceBusChange::DmaRegionAllocated(region));
    state
}

/// A mapping of the first page of [`KERNEL_REGION`] for device `device`
/// of bus `bus`.
fn first_page(bus: u64, device: u64) -> DeviceBusChange {
    DeviceBusChange::DmaRegionMapped(DmaMapping {
        bus,
        device,
        bus_address: KERNEL_REGION.address,
        lpar_address: 0x9A_0000,
        length: 0x1_0000,
    })
}

fn free(state: &DeviceBusState, call: &HypercallRequest) -> HypercallDisposition {
    super::super::dma_free::free_region(call, Some("4.93"), state)
}

#[test]
fn a_free_for_device_4_frees_its_region_and_the_next_allocate_gets_the_address_again() {
    let mut state = holding(KERNEL_REGION);
    // A mapping of bus 1 at the same bus address does not stop the free of
    // the region.
    state.apply(first_page(1, 1));
    let mut expected = HypercallAnswer::lv1_status(0, [0; 7]);
    expected.push_change(DeviceBusChange::DmaRegionFreed(KERNEL_REGION));
    assert_eq!(
        free(&state, &free_call(DMA_STORAGE_DEVICE, 0xC000_0000)),
        HypercallDisposition::Answered(expected)
    );
    state.apply(DeviceBusChange::DmaRegionFreed(KERNEL_REGION));
    assert_eq!(state.dma_regions().count(), 0);

    // The free of the block's only region gives back its segment
    // [OFW-4.93 lv1 a:0x22AC18-0x22AC3C], and the pick takes the first free
    // segment in ascending order [OFW-4.93 lv1 a:0x2D9634-0x2D96A8].
    let r = KERNEL_REGION;
    let again = request(
        ALLOCATE_DEVICE_DMA_REGION,
        &[r.bus, r.device, r.size, r.page_shift, 0],
    );
    let mut expected = HypercallAnswer::lv1_status(0, [0xC000_0000, 0, 0, 0, 0, 0, 0]);
    expected.push_change(DeviceBusChange::DmaRegionAllocated(KERNEL_REGION));
    assert_eq!(
        super::super::dma_region::allocate_region(&again, Some("4.93"), &state),
        HypercallDisposition::Answered(expected)
    );
}

#[test]
fn each_failed_check_of_a_bus_4_free_gets_its_status_and_no_change() {
    // The checks run in this order:
    // 1. the device lookup [OFW-4.93 lv1 a:0x2364E8-0x236508];
    // 2. the open slot [OFW-4.93 lv1 a:0x23650C-0x236538];
    // 3. the region [OFW-4.93 lv1 a:0x2263BC-0x2263C8];
    // 4. its first byte [OFW-4.93 lv1 a:0x2262AC-0x2262B4];
    // 5. its mappings [OFW-4.93 lv1 a:0x2276B8-0x2276C4].
    let held = holding(KERNEL_REGION);
    let mut mapped = holding(KERNEL_REGION);
    mapped.apply(first_page(STORAGE_BUS, DMA_STORAGE_DEVICE));
    let cases = [
        (&held, free_call(7, 0xC000_0000), 0x0000_0002_FFFF_FFFA),
        (
            &held,
            free_call(u64::MAX - 1, 0xC000_0000),
            0x0000_0002_FFFF_FFFA,
        ),
        (&opened(3), free_call(4, 0xA000_0000), 0x0000_0000_FFFF_FFF5),
        (&opened(4), free_call(4, 0xC000_0000), 0x0000_0004_FFFF_FFFA),
        (&held, free_call(4, 0xC001_0000), 0x0000_0004_FFFF_FFFA),
        (&held, free_call(4, 0x9FFF_FFFF), 0x0000_0004_FFFF_FFFA),
        (&mapped, free_call(4, 0xC000_0001), 0x0000_0004_FFFF_FFEF),
        (&mapped, free_call(4, 0xC000_0000), 0x0000_0004_FFFF_FFF7),
    ];
    assert_eq!(cases.len(), 8);
    for (state, call, r3) in cases {
        assert_eq!(
            free(state, &call),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7])),
            "{:X?}",
            call.inputs
        );
    }
}

#[test]
fn a_bus_4_free_whose_answer_no_read_gives_is_a_refusal() {
    let held = holding(KERNEL_REGION);
    let mut cases = vec![
        (free_call(4, 0xA000_0000), LV1_STORAGE_REGION),
        (free_call(4, 0xBFFF_FFFF), LV1_STORAGE_REGION),
    ];
    for device in [0, 1, 2, 3, 5, 6, u64::MAX] {
        cases.push((free_call(device, 0xC000_0000), OTHER_STORAGE_DEVICE));
    }
    assert_eq!(cases.len(), 9);
    for (call, refusal) in cases {
        assert_eq!(
            free(&held, &call),
            refusal.refusal(&call),
            "{:X?}",
            call.inputs
        );
    }
}
