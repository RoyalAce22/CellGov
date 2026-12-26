use super::*;
use crate::answer::HypercallRefusal;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::OPEN_DEVICE;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's wrapper
/// [OFW-4.93 lv2_kernel a:0x800000000009585C].
const KERNEL_SC: u64 = 0x8000_0000_0009_585C;

const DEVICE_1: OpenDevice = OpenDevice { bus: 1, device: 1 };

const DEVICE_2: OpenDevice = OpenDevice { bus: 1, device: 2 };

/// The flags of the kernel's second device 1 call.
const FLAGS: u64 = 2;

/// Device 1's regions as (address, size, page shift), in the order of the
/// device's list and slots 0 to 4 in the capture `lv1_device_dma_slots`.
const CAPTURED: [(u64, u64, u64); 5] = [
    (0xC000_0000, 0x4_0000, 16),
    (0xC008_0000, 0x8_0000, 16),
    (0xC080_0000, 0x80_0000, 16),
    (0xD000_0000, 0x80_0000, 20),
    (0xE000_0000, 0x1_0000, 12),
];

fn request(device: u64, size: u64, page_shift: u64) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..5].copy_from_slice(&[1, device, size, page_shift, FLAGS]);
    HypercallRequest {
        unit: UnitId::new(1),
        number: ALLOCATE_DEVICE_DMA_REGION,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(38_419),
        time_base: 0,
    }
}

fn region(device: u64, (address, size, page_shift): (u64, u64, u64)) -> DmaRegion {
    DmaRegion {
        bus: 1,
        device,
        address,
        size,
        page_shift,
    }
}

fn call(row: (u64, u64, u64)) -> HypercallRequest {
    request(1, row.1, row.2)
}

fn holding(devices: &[OpenDevice], regions: &[DmaRegion]) -> DeviceBusState {
    let mut state = DeviceBusState::default();
    for &device in devices {
        state.apply(DeviceBusChange::Opened(device));
    }
    for &region in regions {
        state.apply(DeviceBusChange::DmaRegionAllocated(region));
    }
    state
}

fn allocate(state: &DeviceBusState, request: &HypercallRequest) -> HypercallDisposition {
    allocate_region(request, Some("4.93"), state)
}

fn refused(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: ALLOCATE_DEVICE_DMA_REGION,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

fn answered(region: DmaRegion) -> HypercallDisposition {
    let mut expected = HypercallAnswer::lv1_status(0, [region.address, 0, 0, 0, 0, 0, 0]);
    expected.push_change(DeviceBusChange::DmaRegionAllocated(region));
    HypercallDisposition::Answered(expected)
}

#[test]
fn the_hypervisor_gives_device_1_its_five_captured_regions_in_order_and_a_sixth_in_the_gap() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let open = HypercallRequest {
        number: OPEN_DEVICE,
        ..request(1, 0, 0)
    };
    assert!(matches!(
        hv.dispatch(&open),
        HypercallDisposition::Answered(ref answer) if answer.r3 == 0
    ));
    assert_eq!(CAPTURED.len(), 5);
    for row in CAPTURED {
        let outputs = match hv.dispatch(&call(row)) {
            HypercallDisposition::Answered(answer) => answer.outputs(),
            HypercallDisposition::Refused(_) => None,
        };
        assert_eq!(
            outputs.map(|registers| registers[0]),
            Some(row.0),
            "{row:X?}"
        );
    }
    let held: Vec<_> = hv.groups().device_bus().dma_regions().collect();
    let expected: Vec<_> = CAPTURED.iter().map(|&row| region(1, row)).collect();
    assert_eq!(held, expected);

    // The gap between the first two regions holds the sixth
    // [OFW-4.93 lv1 a:0x22ADC4-0x22AE34].
    assert_eq!(
        hv.dispatch(&call(CAPTURED[0])),
        answered(region(1, (0xC004_0000, CAPTURED[0].1, CAPTURED[0].2)))
    );
}

#[test]
fn each_later_device_1_call_after_the_earlier_rows_carries_its_captured_region() {
    assert_eq!(CAPTURED.len(), 5);
    for place in 1..CAPTURED.len() {
        let earlier: Vec<_> = CAPTURED[..place]
            .iter()
            .map(|&row| region(1, row))
            .collect();
        let state = holding(&[DEVICE_1], &earlier);
        assert_eq!(
            allocate(&state, &call(CAPTURED[place])),
            answered(region(1, CAPTURED[place])),
            "row {place}"
        );
    }
}

#[test]
fn a_device_1_call_out_of_the_captured_order_gets_the_search_answer() {
    let fresh = holding(&[DEVICE_1], &[]);
    let second = call(CAPTURED[1]);
    assert_eq!(
        allocate(&fresh, &second),
        answered(region(1, (CAPTURED[0].0, CAPTURED[1].1, CAPTURED[1].2)))
    );
    let after_first = holding(&[DEVICE_1], &[region(1, CAPTURED[0])]);
    // The 8 MB region takes the first 8 MB boundary past the head region
    // [OFW-4.93 lv1 a:0x22AD74-0x22ADC0].
    assert_eq!(
        allocate(&after_first, &call(CAPTURED[2])),
        answered(region(1, (0xC080_0000, CAPTURED[2].1, CAPTURED[2].2)))
    );
}

#[test]
fn held_regions_other_than_the_first_captured_rows_get_the_search_answer_or_its_refusal() {
    // The search places the 8 MB region of the third case past both held
    // regions, in the 32 MB block that the 256 KB head region made. A block
    // with no region at offset 0 has no known size, so the search of the
    // first and second cases gets a refusal. lv1's search skips a block of
    // another page shift [OFW-4.93 lv1 a:0x22AD1C-0x22AD50], so no block
    // holds two page shifts, and the model's blocks all lie in the device's
    // first range. The fourth case, with two page shifts in one block, and
    // the fifth, with a region below the range, are states that lv1's search
    // cannot produce, so the model refuses them.
    let moved = DmaRegion {
        address: 0xC010_0000,
        ..region(1, CAPTURED[0])
    };
    let unsettled = |next: &HypercallRequest| refused(next, dma_pool::FREED_POOL.what);
    let cases = [
        (vec![region(1, CAPTURED[1])], None),
        (vec![moved], None),
        (
            vec![region(1, CAPTURED[0]), region(1, CAPTURED[2])],
            Some(0xC100_0000),
        ),
        (
            vec![
                region(1, CAPTURED[0]),
                region(1, (CAPTURED[1].0, CAPTURED[1].1, 20)),
            ],
            None,
        ),
        (
            vec![region(1, (0x8000_0000, CAPTURED[0].1, CAPTURED[0].2))],
            None,
        ),
    ];
    assert_eq!(cases.len(), 5);
    for (held, address) in cases {
        let state = holding(&[DEVICE_1], &held);
        let row = CAPTURED[held.len()];
        let next = call(row);
        let expected = match address {
            Some(address) => answered(region(1, (address, row.1, row.2))),
            None => unsettled(&next),
        };
        assert_eq!(allocate(&state, &next), expected, "{held:X?}");
    }
}

#[test]
fn a_device_1_call_after_an_uncaptured_first_region_gets_the_search_answer() {
    // The first allocation consumes part of a 16 MB block. The next allocation
    // reuses that block at the first aligned free offset.
    let first = region(1, (0xC000_0000, 0x2_0000, 16));
    let fresh = holding(&[DEVICE_1], &[]);
    assert_eq!(
        allocate(&fresh, &request(1, first.size, first.page_shift)),
        answered(first)
    );
    let after_first = holding(&[DEVICE_1], &[first]);
    assert_eq!(
        allocate(&after_first, &call(CAPTURED[0])),
        answered(region(1, (0xC004_0000, CAPTURED[0].1, CAPTURED[0].2)))
    );
}

#[test]
fn a_device_1_or_2_call_after_six_held_regions_gets_minus_2_and_no_region() {
    // lv1 returns -2 in two cases:
    // - its search gives no region
    //   [OFW-4.93 lv1 a:0x22AF70] [OFW-4.93 lv1 a:0x23D544-0x23D548];
    // - its search gives a region, but none of the six slots is free
    //   [OFW-4.93 lv1 a:0x23D54C-0x23D590].
    //
    // No step sets a mark
    // [OFW-4.93 lv1 a:0x226890] [OFW-4.93 lv1 a:0x237148-0x237154].
    let no_slot =
        HypercallDisposition::Answered(HypercallAnswer::lv1_status(0x0000_0000_FFFF_FFFE, [0; 7]));
    for device in [1, 2] {
        let six: Vec<_> = (0..6)
            .map(|i| region(device, (0xC000_0000 + i * 0x1_0000, 0x1_0000, 12)))
            .collect();
        let state = holding(&[DEVICE_1, DEVICE_2], &six);
        // lv1's search gives a region for each of the first three calls:
        // 1. in the held block;
        // 2. in a new block of one I/O segment;
        // 3. in a new block of two segments.
        // The fourth call needs 16 segments [OFW-4.93 lv1 a:0x22A42C-0x22A45C],
        // and the range has four [OFW-4.93 lv1 a:0x22CD80], so the search
        // gives no region.
        for (size, page_shift) in [
            (0x1_0000, 12),
            (0x10_0000, 20),
            (1 << 29, 24),
            (1 << 32, 24),
        ] {
            assert_eq!(
                allocate(&state, &request(device, size, page_shift)),
                no_slot,
                "device {device} size {size:#x}"
            );
        }
        // An earlier check still gives its own status.
        let too_large = request(device, 1 << 33, 24);
        assert_eq!(
            allocate(&state, &too_large),
            HypercallDisposition::Answered(HypercallAnswer::lv1_status(
                0x0000_0000_FFFF_FFEF,
                [0; 7]
            )),
            "device {device}"
        );
        let rounds_to_0 = request(device, (1 << 63) + 0x1000, 12);
        assert_eq!(
            allocate(&state, &rounds_to_0),
            refused(&rounds_to_0, dma_pool::ROUNDED_SIZE_ZERO.what),
            "device {device}"
        );
        // With one slot free, the region takes the end of the last entry
        // [OFW-4.93 lv1 a:0x22AFF4-0x22B004].
        let five = holding(&[DEVICE_1, DEVICE_2], &six[..5]);
        assert_eq!(
            allocate(&five, &request(device, 0x1_0000, 12)),
            answered(six[5]),
            "device {device}"
        );
    }
}
