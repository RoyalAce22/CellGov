//! `allocate_device_dma_region` after a close and a new open of the
//! device, through the hypervisor's own handlers.

use super::*;
use crate::answer::HypercallRefusal;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{CLOSE_DEVICE, FREE_DEVICE_DMA_REGION, OPEN_DEVICE};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's wrapper
/// [OFW-4.93 lv2_kernel a:0x800000000009585C].
const KERNEL_SC: u64 = 0x8000_0000_0009_585C;

const DEVICE_1: OpenDevice = OpenDevice { bus: 1, device: 1 };

const DEVICE_2: OpenDevice = OpenDevice { bus: 1, device: 2 };

/// The flags of the kernel's device 1 and device 2 calls.
const SLOT_FLAGS: u64 = 1;

/// The call `number` with `registers` as r3 onward.
fn call(number: u64, registers: &[u64]) -> HypercallRequest {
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
        tick: GuestTicks::new(38_419),
    }
}

/// The device's captured regions at 4.93, in the order of the calls.
fn captured(device: OpenDevice) -> Vec<DmaRegion> {
    game_os_dma_regions("4.93", device.bus, device.device)
        .map(|row| DmaRegion {
            bus: device.bus,
            device: device.device,
            address: row.address,
            size: row.size,
            page_shift: row.page_shift,
        })
        .collect()
}

fn allocate(device: OpenDevice, region: DmaRegion) -> HypercallRequest {
    let flags = if device == NETWORK_DEVICE {
        0
    } else {
        SLOT_FLAGS
    };
    call(
        ALLOCATE_DEVICE_DMA_REGION,
        &[
            device.bus,
            device.device,
            region.size,
            region.page_shift,
            flags,
        ],
    )
}

/// The r3 of an answered `disposition`.
fn r3_of(disposition: &HypercallDisposition) -> u64 {
    match disposition {
        HypercallDisposition::Answered(answer) => answer.r3,
        HypercallDisposition::Refused(refusal) => panic!("{refusal:?}"),
    }
}

/// Sends `request` and asserts that the answer's r3 is 0.
fn dispatch_ok(hv: &mut Hypervisor, request: &HypercallRequest) {
    assert_eq!(r3_of(&hv.dispatch(request)), 0, "{request:?}");
}

/// The bus address that an answered `disposition` gives in r4.
fn address_of(disposition: &HypercallDisposition) -> Option<u64> {
    match disposition {
        HypercallDisposition::Answered(answer) => answer.outputs().map(|out| out[0]),
        HypercallDisposition::Refused(_) => None,
    }
}

fn freed_pool_refusal(request: &HypercallRequest) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: ALLOCATE_DEVICE_DMA_REGION,
        unit: request.unit,
        pc: request.pc,
        what: FREED_POOL.what,
    })
}

fn open(hv: &mut Hypervisor, device: OpenDevice) {
    dispatch_ok(hv, &call(OPEN_DEVICE, &[device.bus, device.device, 0]));
}

fn close(hv: &mut Hypervisor, device: OpenDevice) {
    dispatch_ok(hv, &call(CLOSE_DEVICE, &[device.bus, device.device]));
}

fn hypervisor() -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv
}

/// Opens `device`, allocates its first `count` captured regions, closes
/// it, opens it again and returns the hypervisor.
fn reopened_after_allocating(device: OpenDevice, count: usize) -> Hypervisor {
    let mut hv = hypervisor();
    open(&mut hv, device);
    let rows = captured(device);
    assert!(rows.len() >= count, "{device:?} has {} rows", rows.len());
    for &row in &rows[..count] {
        assert_eq!(
            address_of(&hv.dispatch(&allocate(device, row))),
            Some(row.address)
        );
    }
    close(&mut hv, device);
    let not_open = allocate(device, rows[0]);
    assert_eq!(r3_of(&hv.dispatch(&not_open)), DMA_REGION_NOT_OPEN_R3);
    open(&mut hv, device);
    hv
}

/// The close frees each region of the partition, and only lv1's destroy
/// of the blocks' owner keeps the free from giving back a segment
/// [OFW-4.93 lv1 a:0x2CBF6C-0x2CC0FC] [OFW-4.93 lv1 a:0x3049C8]. The pick
/// of a new range takes the first free segment in ascending order
/// [OFW-4.93 lv1 a:0x2D9634-0x2D96A8].
#[test]
fn a_reopened_device_gets_its_captured_regions_again_in_order() {
    for (device, allocated, count) in [(NETWORK_DEVICE, 1, 1), (DEVICE_1, 2, 5)] {
        let mut hv = reopened_after_allocating(device, allocated);
        assert_eq!(hv.groups().device_bus().dma_regions().count(), 0);
        assert!(!hv.groups().device_bus().pool_freed(device));
        let rows = captured(device);
        assert_eq!(rows.len(), count, "{device:?}");
        for row in &rows {
            assert_eq!(
                address_of(&hv.dispatch(&allocate(device, *row))),
                Some(row.address),
                "{device:?}"
            );
        }
        assert_eq!(hv.groups().device_bus().regions_of(device).count(), count);
    }
}

/// A free that leaves the partition another region of the device leaves
/// a gap whose fit no capture gives [OFW-4.93 lv1 a:0x22ADC4-0x22AE34].
/// A free of the last region gives back the emptied blocks.
#[test]
fn a_free_with_another_region_held_refuses_and_a_free_of_the_last_clears_the_record() {
    let mut hv = hypervisor();
    open(&mut hv, DEVICE_1);
    let rows = captured(DEVICE_1);
    for &row in &rows[..2] {
        assert_eq!(
            address_of(&hv.dispatch(&allocate(DEVICE_1, row))),
            Some(row.address)
        );
    }
    let free = |region: DmaRegion| {
        call(
            FREE_DEVICE_DMA_REGION,
            &[region.bus, region.device, region.address],
        )
    };
    dispatch_ok(&mut hv, &free(rows[1]));
    assert!(hv.groups().device_bus().pool_freed(DEVICE_1));
    let request = allocate(DEVICE_1, rows[1]);
    assert_eq!(hv.dispatch(&request), freed_pool_refusal(&request));

    dispatch_ok(&mut hv, &free(rows[0]));
    assert!(!hv.groups().device_bus().pool_freed(DEVICE_1));
    assert_eq!(
        address_of(&hv.dispatch(&allocate(DEVICE_1, rows[0]))),
        Some(rows[0].address)
    );
}

/// The pool function takes each device's pool by the device's index
/// [OFW-4.93 lv1 a:0x22D3B0-0x22D3F0]. The free and the search use the
/// allocator that the pool's word at +160 selects. lv1's init gives that
/// word 8 for device 1 and 9 for device 2
/// [OFW-4.93 lv1 a:0x3A9A4C-0x3A9A5C] [OFW-4.93 lv1 a:0x3A9AA0-0x3A9AB0].
/// So a close that freed device 1's regions leaves device 2's answers.
#[test]
fn a_close_that_freed_device_1_regions_leaves_device_2_its_first_captured_region() {
    let mut hv = reopened_after_allocating(DEVICE_1, 1);
    open(&mut hv, DEVICE_2);
    let first = captured(DEVICE_2)[0];
    assert_eq!(
        address_of(&hv.dispatch(&allocate(DEVICE_2, first))),
        Some(first.address)
    );
    assert_eq!(hv.groups().device_bus().freed_pools().count(), 0);
}

/// The close calls the free method only for each region of the caller
/// [OFW-4.93 lv1 a:0x2295E8-0x22960C], so a close with no region held
/// frees nothing.
#[test]
fn a_close_with_no_region_held_leaves_the_first_captured_region() {
    let mut hv = reopened_after_allocating(DEVICE_1, 0);
    assert!(!hv.groups().device_bus().pool_freed(DEVICE_1));
    let first = captured(DEVICE_1)[0];
    assert_eq!(
        address_of(&hv.dispatch(&allocate(DEVICE_1, first))),
        Some(first.address)
    );
}
