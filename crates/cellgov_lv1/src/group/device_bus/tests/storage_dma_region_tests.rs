use super::super::{dma_pool, DeviceBusChange, DmaRegion, StorageDeviceOpen};
use super::*;
use crate::answer::{HypercallAnswer, HypercallRefusal};
use cellgov_diag::Gap;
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

/// The Blu-ray drive, storage device 2.
const DRIVE: u64 = 2;

/// The disk, storage device 3.
const DISK: u64 = 3;

/// The storage device that holds the flash volumes, device 4.
const FLASH: u64 = 4;

const DEVICES: [u64; 3] = [DRIVE, DISK, FLASH];

/// The size and the page shift of the 4.93 kernel boot's call for device
/// 4: 64 KB with pages of 64 KB.
const KERNEL_SHAPE: (u64, u64) = (0x1_0000, 16);

/// The size and the page shift of the 4.93 boot's call for the drive:
/// 256 KB with pages of 64 KB.
const DRIVE_SHAPE: (u64, u64) = (0x4_0000, 16);

/// The bus address of the first segment of the partition's range, for the
/// controller of the drive [OFW-4.93 lv1 a:0x22CE14-0x22CE28] and of the
/// disk [OFW-4.93 lv1 a:0x22CE2C-0x22CE40]
/// [OFW-4.93 lv1 a:0x22D6B8-0x22D6F0].
///
/// Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
/// `lv1.device_bus.dma_region_of_storage_device_4.21`,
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

fn kernel_call(device: u64) -> HypercallRequest {
    request(device, KERNEL_SHAPE, 0)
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

fn opened(devices: &[u64]) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    for &device in devices {
        state.apply(DeviceBusChange::StorageDeviceOpened(StorageDeviceOpen {
            device,
            r5: KERNEL_OPEN_R5,
        }));
    }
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

fn refused(request: &HypercallRequest, what: Gap) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: ALLOCATE_DEVICE_DMA_REGION,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// Each device with its count of held regions.
type Held<'a> = &'a [(u64, u64)];

/// The device of a call, the held regions, whether a region of bus 1 is
/// held, the shape of the call and the answer's address.
type AddressRow = (u64, Held<'static>, bool, (u64, u64), u64);

/// Each device of [`DEVICES`] open. The regions of each device of `held`
/// have the kernel's shape and follow each other from [`FIRST_ADDRESS`].
fn holding(held: Held<'_>) -> DeviceBusState {
    let mut state = opened(&DEVICES);
    for &(device, count) in held {
        for index in 0..count {
            state.apply(DeviceBusChange::DmaRegionAllocated(DmaRegion {
                address: FIRST_ADDRESS + index * KERNEL_SHAPE.0,
                ..region(STORAGE_BUS, device, KERNEL_SHAPE)
            }));
        }
    }
    state
}

/// Each device of [`DEVICES`] open, with a region of 256 MB in each of the
/// four segments of `device`'s range.
fn full_range(device: u64) -> DeviceBusState {
    let mut state = opened(&DEVICES);
    for segment in 0..4 {
        state.apply(DeviceBusChange::DmaRegionAllocated(DmaRegion {
            address: FIRST_ADDRESS + segment * 0x1000_0000,
            ..region(STORAGE_BUS, device, (0x1000_0000, 24))
        }));
    }
    state
}

/// Each device of [`DEVICES`] open, with 4 regions of the drive in 3
/// segments of its own range, whose second regions hold all 4 segments of
/// theirs.
///
/// Device 4's region of 4 KB makes the first block of the second regions,
/// of 512 KB. The drive's first region of 256 KB takes the block's second
/// half, and the block keeps its size after the free of device 4's region.
/// The drive's next region of 256 KB then fits in the drive's own block of
/// 32 MB, and its second region needs a new block
/// [OFW-4.93 lv1 a:0x22A48C-0x22A4FC] [OFW-4.93 lv1 a:0x22AD74-0x22ADC0]
/// [OFW-4.93 lv1 a:0x22AFF4-0x22B004]. Each other page shift needs a new
/// block in both ranges.
fn second_range_full_beside_a_free_segment() -> DeviceBusState {
    let mut state = opened(&DEVICES);
    let flash = region(STORAGE_BUS, FLASH, (0x1000, 12));
    let drive = |address, shape| {
        DeviceBusChange::DmaRegionAllocated(DmaRegion {
            address,
            ..region(STORAGE_BUS, DRIVE, shape)
        })
    };
    for change in [
        DeviceBusChange::DmaRegionAllocated(flash),
        drive(FIRST_ADDRESS, (0x4_0000, 12)),
        DeviceBusChange::DmaRegionFreed(flash),
        drive(0xC004_0000, (0x4_0000, 12)),
        drive(0xD000_0000, (0x1_0000, 16)),
        drive(0xE000_0000, (0x10_0000, 20)),
    ] {
        state.apply(change);
    }
    state
}

#[test]
fn a_region_of_a_storage_device_gets_the_address_of_lv1s_block_search() {
    // A first region gets the first segment, beside regions of bus 1 too.
    // Another page shift needs a block of its own, in the next segment of
    // 256 MB. The second regions of the kernel's shape share one block of
    // 8 MB in a range that the three devices share
    // [OFW-4.93 lv1 a:0x22CE44-0x22CE58] [OFW-4.93 lv1 a:0x22CD80]. A
    // region of bus 1 takes no segment of that range.
    //
    // Facts: `topic:lv1.device_bus.dma_block_search`,
    // `topic:lv1.device_bus.a_new_dma_block`,
    // `topic:lv1.device_bus.dma_of_storage_device_2`.
    //
    // The disk and device 4 share one allocator, so a region of one is
    // beside the regions of the other.
    let cases: [AddressRow; 29] = [
        (DISK, &[], false, KERNEL_SHAPE, FIRST_ADDRESS),
        (DISK, &[(DRIVE, 3)], false, KERNEL_SHAPE, FIRST_ADDRESS),
        (DISK, &[(FLASH, 1)], false, (0x1000, 12), 0xD000_0000),
        (DISK, &[(FLASH, 2)], false, KERNEL_SHAPE, 0xC002_0000),
        (
            DISK,
            &[(DISK, 3), (DRIVE, 1)],
            false,
            KERNEL_SHAPE,
            0xC003_0000,
        ),
        (DRIVE, &[], false, DRIVE_SHAPE, FIRST_ADDRESS),
        (DRIVE, &[], true, DRIVE_SHAPE, FIRST_ADDRESS),
        (DRIVE, &[(DRIVE, 1)], false, (0x1000, 12), 0xD000_0000),
        (DRIVE, &[(DRIVE, 1)], false, DRIVE_SHAPE, 0xC004_0000),
        (DRIVE, &[(DRIVE, 3)], false, KERNEL_SHAPE, 0xC003_0000),
        (DRIVE, &[(DRIVE, 61)], false, KERNEL_SHAPE, 0xC03D_0000),
        (DRIVE, &[(DRIVE, 61)], true, KERNEL_SHAPE, 0xC03D_0000),
        (DRIVE, &[(FLASH, 3)], false, DRIVE_SHAPE, FIRST_ADDRESS),
        (
            DRIVE,
            &[(DRIVE, 1), (FLASH, 2)],
            false,
            KERNEL_SHAPE,
            0xC001_0000,
        ),
        (FLASH, &[], false, (0x1000, 12), FIRST_ADDRESS),
        (FLASH, &[], false, KERNEL_SHAPE, FIRST_ADDRESS),
        (FLASH, &[], false, (0x1000_0000, 24), FIRST_ADDRESS),
        (FLASH, &[], true, (0x1000, 12), FIRST_ADDRESS),
        (FLASH, &[], true, KERNEL_SHAPE, FIRST_ADDRESS),
        (FLASH, &[], true, (0x1000_0000, 24), FIRST_ADDRESS),
        (FLASH, &[(DISK, 1)], false, KERNEL_SHAPE, 0xC001_0000),
        (FLASH, &[(DRIVE, 3)], false, KERNEL_SHAPE, FIRST_ADDRESS),
        (FLASH, &[(FLASH, 1)], false, (0x1000, 12), 0xD000_0000),
        (FLASH, &[(FLASH, 1)], false, KERNEL_SHAPE, 0xC001_0000),
        (FLASH, &[(FLASH, 1)], false, (0x2_0000, 16), 0xC002_0000),
        (FLASH, &[(FLASH, 3)], false, KERNEL_SHAPE, 0xC003_0000),
        (FLASH, &[(FLASH, 3)], true, KERNEL_SHAPE, 0xC003_0000),
        (FLASH, &[(FLASH, 59)], false, KERNEL_SHAPE, 0xC03B_0000),
        (
            FLASH,
            &[(DISK, 30), (DRIVE, 61)],
            false,
            KERNEL_SHAPE,
            0xC01E_0000,
        ),
    ];
    for (device, held, beside_bus_1, shape, address) in cases {
        let mut state = holding(held);
        if beside_bus_1 {
            state.apply(DeviceBusChange::DmaRegionAllocated(region(
                1,
                DRIVE,
                (0x4_0000, 16),
            )));
        }
        assert_eq!(
            allocate(&state, &request(device, shape, 0)),
            allocated(DmaRegion {
                address,
                ..region(STORAGE_BUS, device, shape)
            }),
            "{device} {held:?} {beside_bus_1} {shape:X?}"
        );
    }

    let mut state = holding(&[]);
    let calls = [
        (FLASH, KERNEL_SHAPE, FIRST_ADDRESS),
        (DISK, KERNEL_SHAPE, 0xC001_0000),
        (DISK, (0x80_0000, 16), 0xD000_0000),
        (DISK, KERNEL_SHAPE, 0xC002_0000),
    ];
    for (device, shape, address) in calls {
        let answer = DmaRegion {
            address,
            ..region(STORAGE_BUS, device, shape)
        };
        assert_eq!(
            allocate(&state, &request(device, shape, 0)),
            allocated(answer),
            "{device} {shape:X?}"
        );
        state.apply(DeviceBusChange::DmaRegionAllocated(answer));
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
    let none = DeviceBusState::default();
    let open = opened(&DEVICES);
    // The regions of the disk and of device 4 fill one range.
    for (device, holder) in [
        (DRIVE, DRIVE),
        (DISK, DISK),
        (DISK, FLASH),
        (FLASH, DISK),
        (FLASH, FLASH),
    ] {
        let others: Vec<u64> = DEVICES.into_iter().filter(|&d| d != device).collect();
        let other = opened(&others);
        let full = full_range(holder);
        let second_full = second_range_full_beside_a_free_segment();
        let of = |shape, flags| request(device, shape, flags);
        let cases = [
            (&open, request(7, (0, 13), 3), 0x0000_0002_FFFF_FFFA),
            (
                &open,
                request(u64::MAX - 1, KERNEL_SHAPE, 0),
                0x0000_0002_FFFF_FFFA,
            ),
            (&none, of((0, 13), 3), 0x0000_0000_FFFF_FFF5),
            (&other, kernel_call(device), 0x0000_0000_FFFF_FFF5),
            (&open, of((0, 13), 1), 0x0000_0010_FFFF_FFF1),
            (&open, of(KERNEL_SHAPE, 2), 0x0000_0010_FFFF_FFF1),
            (&open, of((0, 13), 0), 0x0000_0004_FFFF_FFEF),
            (&open, of((0x1_0000, 13), 0), 0x0000_0008_FFFF_FFEF),
            (&open, of((0x1_0000, 20), 0), 0x0000_0004_FFFF_FFEF),
            (&open, of((0x2_0000_0000, 24), 0), 0x0000_0000_FFFF_FFEF),
            (&full, kernel_call(device), 0x0000_0000_FFFF_FFFE),
            (&full, of((0x100_0000, 24), 0), 0x0000_0000_FFFF_FFFE),
            (&second_full, of((0x100_0000, 24), 0), 0x0000_0000_FFFF_FFFE),
        ];
        assert_eq!(cases.len(), 13);
        for (state, call, r3) in cases {
            assert_eq!(allocate(state, &call), answered(r3), "{:X?}", call.inputs);
        }
    }
}

#[test]
fn a_bus_4_call_whose_answer_no_read_gives_is_a_refusal() {
    // Each device has a table of 64 entries, and lv1's own entries, 2 for
    // the drive and 4 for device 4, can fill the rest from 62 and 60
    // regions
    // [OFW-4.93 lv1 a:0x2587B4-0x258814] [OFW-4.93 lv1 a:0x255638-0x255644]
    // [OFW-4.93 lv1 a:0x2AC324-0x2AC364].
    let open = holding(&[]);
    let mut cases = vec![
        (
            holding(&[(DISK, 60)]),
            kernel_call(DISK),
            FULL_REGION_TABLE.what,
        ),
        (
            holding(&[(DISK, 30), (FLASH, 30)]),
            kernel_call(FLASH),
            FULL_REGION_TABLE.what,
        ),
        (
            holding(&[(DRIVE, 62)]),
            kernel_call(DRIVE),
            FULL_REGION_TABLE.what,
        ),
        (
            holding(&[(FLASH, 60)]),
            kernel_call(FLASH),
            FULL_REGION_TABLE.what,
        ),
    ];
    for device in DEVICES {
        cases.push((
            open.clone(),
            request(device, (0x2000_0000, 24), 0),
            dma_pool::EMPTY_POOL_LARGE.what,
        ));
    }
    // The own range of the disk is empty while the range of the second
    // regions holds the drive's.
    cases.push((
        holding(&[(DRIVE, 1)]),
        request(DISK, (0x2000_0000, 24), 0),
        dma_pool::EMPTY_POOL_LARGE.what,
    ));
    for device in [0, 1, 5, 6, u64::MAX] {
        cases.push((open.clone(), kernel_call(device), OTHER_STORAGE_DEVICE.what));
    }
    assert_eq!(cases.len(), 13);
    for (state, call, what) in cases {
        assert_eq!(
            allocate(&state, &call),
            refused(&call, what),
            "{:X?}",
            call.inputs
        );
    }
}

#[test]
fn a_bus_4_call_at_a_firmware_with_no_storage_allocator_is_a_refusal() {
    for device in DEVICES {
        let call = kernel_call(device);
        assert_eq!(
            allocate_storage_region(&call, "4.92", &opened(&[device])),
            refused(&call, NO_STORAGE_ALLOCATOR.what),
            "{device}"
        );
    }
}
