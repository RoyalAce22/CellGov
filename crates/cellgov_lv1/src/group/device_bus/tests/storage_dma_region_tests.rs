use super::super::{dma_pool, DeviceBusChange, DmaRegion, StorageDeviceOpen};
use super::*;
use crate::answer::{HypercallAnswer, HypercallRefusal};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::ALLOCATE_DEVICE_DMA_REGION;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's wrapper
/// [OFW-4.93 lv2_kernel a:0x800000000009585C].
const KERNEL_SC: u64 = 0x8000_0000_0009_585C;

/// The r5 of the kernel's storage device open
/// [OFW-4.93 lv2_kernel a:0x80000000000ac0fc]
/// [OFW-4.93 lv2_kernel a:0x80000000000ac118].
const KERNEL_OPEN_R5: u64 = 0x8000_0000_0000_0000;

/// The size and the page shift of the 4.93 kernel boot's call for device
/// 4: 64 KB with pages of 64 KB.
const KERNEL_SHAPE: (u64, u64) = (0x1_0000, 16);

/// The bus address of the first segment of the disk controller's range
/// for the partition [OFW-4.93 lv1 a:0x22CE2C-0x22CE40]
/// [OFW-4.93 lv1 a:0x22D6B8-0x22D6F0].
///
/// Facts: `lv1.device_bus.dma_region_of_storage_device_4.21`,
/// `lv1.device_bus.dma_region_of_storage_device_4.22`,
/// `lv1.device_bus.dma_region_pool.12`.
const FIRST_ADDRESS: u64 = 0xC000_0000;

fn request(device: u64, (size, page_shift): (u64, u64), flags: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..5].copy_from_slice(&[STORAGE_BUS, device, size, page_shift, flags]);
    HypercallRequest {
        unit: UnitId::new(1),
        number: ALLOCATE_DEVICE_DMA_REGION,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(59_585),
        time_base: 0,
    }
}

fn kernel_call() -> HypercallRequest {
    request(DMA_STORAGE_DEVICE, KERNEL_SHAPE, 0)
}

fn region(bus: u64, device: u64, (size, page_shift): (u64, u64)) -> DmaRegion {
    DmaRegion {
        bus,
        device,
        address: FIRST_ADDRESS,
        size,
        page_shift,
    }
}

fn opened(device: u64) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    state.apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
        device,
        r5: KERNEL_OPEN_R5,
    }));
    state
}

fn holding(held: DmaRegion) -> DeviceBusState {
    let mut state = opened(DMA_STORAGE_DEVICE);
    state.apply(DeviceBusChange::DmaRegionAllocated(held));
    state
}

fn allocate(state: &DeviceBusState, request: &HypercallRequest) -> HypercallDisposition {
    super::super::dma_region::allocate_region(request, Some("4.93"), state)
}

fn answered(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7]))
}

fn allocated(region: DmaRegion) -> HypercallDisposition {
    let mut expected = HypercallAnswer::lv1_status(0, [region.address, 0, 0, 0, 0, 0, 0]);
    expected.push_change(DeviceBusChange::DmaRegionAllocated(region));
    HypercallDisposition::Answered(expected)
}

fn refused(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: ALLOCATE_DEVICE_DMA_REGION,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

#[test]
fn a_first_region_of_device_4_gets_the_first_segment_beside_regions_of_bus_1() {
    let shapes = [KERNEL_SHAPE, (0x1000, 12), (0x1000_0000, 24)];
    assert_eq!(shapes.len(), 3);
    for shape in shapes {
        for state in [
            opened(DMA_STORAGE_DEVICE),
            holding(region(1, 1, (0x4_0000, 16))),
        ] {
            assert_eq!(
                allocate(&state, &request(DMA_STORAGE_DEVICE, shape, 0)),
                allocated(region(STORAGE_BUS, DMA_STORAGE_DEVICE, shape)),
                "{shape:X?}"
            );
        }
    }
}

#[test]
fn each_failed_check_of_a_bus_4_call_gets_its_status_and_no_change() {
    // The checks run in this order:
    // 1. the lookup [OFW-4.93 lv1 a:0x2364E8-0x236508];
    // 2. the open slot [OFW-4.93 lv1 a:0x23650C-0x236538];
    // 3. the flags [OFW-4.93 lv1 a:0x237008-0x237024];
    // 4. the size and the page shift [OFW-4.93 lv1 a:0x226848-0x22688C].
    let (none, open) = (DeviceBusState::default(), opened(DMA_STORAGE_DEVICE));
    let of_4 = |shape, flags| request(DMA_STORAGE_DEVICE, shape, flags);
    let cases = [
        (&open, request(7, (0, 13), 3), 0x0000_0002_FFFF_FFFA),
        (
            &open,
            request(u64::MAX - 1, KERNEL_SHAPE, 0),
            0x0000_0002_FFFF_FFFA,
        ),
        (&none, of_4((0, 13), 3), 0x0000_0000_FFFF_FFF5),
        (&opened(3), kernel_call(), 0x0000_0000_FFFF_FFF5),
        (&open, of_4((0, 13), 1), 0x0000_0010_FFFF_FFF1),
        (&open, of_4(KERNEL_SHAPE, 2), 0x0000_0010_FFFF_FFF1),
        (&open, of_4((0, 13), 0), 0x0000_0004_FFFF_FFEF),
        (&open, of_4((0x1_0000, 13), 0), 0x0000_0008_FFFF_FFEF),
        (&open, of_4((0x1_0000, 20), 0), 0x0000_0004_FFFF_FFEF),
        (&open, of_4((0x2_0000_0000, 24), 0), 0x0000_0000_FFFF_FFEF),
    ];
    assert_eq!(cases.len(), 10);
    for (state, call, r3) in cases {
        assert_eq!(allocate(state, &call), answered(r3), "{:X?}", call.inputs);
    }
}

#[test]
fn a_bus_4_call_whose_answer_no_read_gives_is_a_refusal() {
    let open = opened(DMA_STORAGE_DEVICE);
    let held = holding(region(STORAGE_BUS, DMA_STORAGE_DEVICE, KERNEL_SHAPE));
    let mut cases = vec![
        (&held, kernel_call(), NEXT_STORAGE_REGION.what),
        (
            &open,
            request(DMA_STORAGE_DEVICE, (0x2000_0000, 24), 0),
            dma_pool::EMPTY_POOL_LARGE.what,
        ),
    ];
    for device in [0, 1, 2, 3, 5, 6, u64::MAX] {
        cases.push((
            &open,
            request(device, KERNEL_SHAPE, 0),
            OTHER_STORAGE_DEVICE.what,
        ));
    }
    assert_eq!(cases.len(), 9);
    for (state, call, what) in cases {
        assert_eq!(
            allocate(state, &call),
            refused(&call, what),
            "{:X?}",
            call.inputs
        );
    }
}

#[test]
fn a_bus_4_call_at_a_firmware_with_no_storage_allocator_is_a_refusal() {
    let call = kernel_call();
    assert_eq!(
        allocate_storage_region(&call, "4.92", &opened(DMA_STORAGE_DEVICE)),
        refused(&call, NO_STORAGE_ALLOCATOR.what)
    );
}
