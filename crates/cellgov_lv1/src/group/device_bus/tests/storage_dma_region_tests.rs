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

/// Device 4 open and `count` regions of the kernel's shape, one after the
/// other from [`FIRST_ADDRESS`].
fn holding_kernel_regions(count: u64) -> DeviceBusState {
    let mut state = opened(DMA_STORAGE_DEVICE);
    for index in 0..count {
        state.apply(DeviceBusChange::DmaRegionAllocated(kernel_region(index)));
    }
    state
}

/// Region `index` of [`holding_kernel_regions`].
fn kernel_region(index: u64) -> DmaRegion {
    DmaRegion {
        address: FIRST_ADDRESS + index * KERNEL_SHAPE.0,
        ..region(STORAGE_BUS, DMA_STORAGE_DEVICE, KERNEL_SHAPE)
    }
}

#[test]
fn a_region_of_device_4_gets_the_address_of_lv1s_block_search() {
    // A first region gets the first segment, beside regions of bus 1 too.
    // Another page shift needs a block of its own, in the next segment of
    // 256 MB. At 59 regions of the partition, lv1's own 4 leave the last
    // of the 64 entries free
    // [OFW-4.93 lv1 a:0x2587B4-0x258814] [OFW-4.93 lv1 a:0x255638-0x255644]
    // [OFW-4.93 lv1 a:0x2AC324-0x2AC364]. A region of bus 1 takes no
    // entry of that table.
    //
    // Facts: `topic:lv1.device_bus.dma_block_search`,
    // `topic:lv1.device_bus.a_new_dma_block`.
    //
    // Each row gives the number of regions that device 4 holds, whether a
    // region of bus 1 is held, the shape of the call and the answer's address.
    let cases = [
        (0, false, (0x1000, 12), FIRST_ADDRESS),
        (0, false, KERNEL_SHAPE, FIRST_ADDRESS),
        (0, false, (0x1000_0000, 24), FIRST_ADDRESS),
        (0, true, (0x1000, 12), FIRST_ADDRESS),
        (0, true, KERNEL_SHAPE, FIRST_ADDRESS),
        (0, true, (0x1000_0000, 24), FIRST_ADDRESS),
        (1, false, (0x1000, 12), 0xD000_0000),
        (1, false, KERNEL_SHAPE, 0xC001_0000),
        (1, false, (0x2_0000, 16), 0xC002_0000),
        (59, false, KERNEL_SHAPE, 0xC03B_0000),
        (59, true, KERNEL_SHAPE, 0xC03B_0000),
    ];
    assert_eq!(cases.len(), 11);
    for (count, beside_bus_1, shape, address) in cases {
        let mut state = holding_kernel_regions(count);
        if beside_bus_1 {
            state.apply(DeviceBusChange::DmaRegionAllocated(region(
                1,
                1,
                (0x4_0000, 16),
            )));
        }
        assert_eq!(
            allocate(&state, &request(DMA_STORAGE_DEVICE, shape, 0)),
            allocated(DmaRegion {
                address,
                ..region(STORAGE_BUS, DMA_STORAGE_DEVICE, shape)
            }),
            "{count} {beside_bus_1} {shape:X?}"
        );
    }
}

#[test]
fn each_failed_check_of_a_bus_4_call_gets_its_status_and_no_change() {
    // The checks run in this order:
    // 1. the lookup [OFW-4.93 lv1 a:0x2364E8-0x236508];
    // 2. the open slot [OFW-4.93 lv1 a:0x23650C-0x236538];
    // 3. the flags [OFW-4.93 lv1 a:0x237008-0x237024];
    // 4. the size and the page shift [OFW-4.93 lv1 a:0x226848-0x22688C];
    // 5. a new block in a full range, whose -2 the region methods pass on
    //    [OFW-4.93 lv1 a:0x258714-0x258758] [OFW-4.93 lv1 a:0x25DBD0-0x25DBDC]
    //    [OFW-4.93 lv1 a:0x2269F8-0x226A28].
    let (none, open) = (DeviceBusState::default(), opened(DMA_STORAGE_DEVICE));
    let mut full = opened(DMA_STORAGE_DEVICE);
    for segment in 0..4 {
        full.apply(DeviceBusChange::DmaRegionAllocated(DmaRegion {
            address: FIRST_ADDRESS + segment * 0x1000_0000,
            ..region(STORAGE_BUS, DMA_STORAGE_DEVICE, (0x1000_0000, 24))
        }));
    }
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
        (&full, kernel_call(), 0x0000_0000_FFFF_FFFE),
        (&full, of_4((0x100_0000, 24), 0), 0x0000_0000_FFFF_FFFE),
    ];
    assert_eq!(cases.len(), 12);
    for (state, call, r3) in cases {
        assert_eq!(allocate(state, &call), answered(r3), "{:X?}", call.inputs);
    }
}

#[test]
fn a_bus_4_call_whose_answer_no_read_gives_is_a_refusal() {
    let open = opened(DMA_STORAGE_DEVICE);
    let full = holding_kernel_regions(60);
    let mut cases = vec![
        (&full, kernel_call(), FULL_REGION_TABLE.what),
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
