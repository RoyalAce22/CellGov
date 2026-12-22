use super::*;
use crate::answer::HypercallAnswer;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::OPEN_DEVICE;
use cellgov_ps3_abi::lv1::status::zero_extended;
use cellgov_ps3_abi::lv1::storage_region::{
    CREATE_REGION_BAD_RANGE_STATUS, CREATE_REGION_OVERLAP_STATUS,
};
use cellgov_time::GuestTicks;

/// The `sc` of the kernel's `open_device` of a storage device
/// [OFW-4.93 lv2_kernel a:0x80000000000ac120].
const KERNEL_OPEN_SC: u64 = 0x8000_0000_000A_C120;

/// The `sc` of the kernel's `open_device` of the storage bus
/// [OFW-4.93 lv2_kernel a:0x80000000000AE110].
const KERNEL_BUS_OPEN_SC: u64 = 0x8000_0000_000A_E110;

/// The `sc` of the kernel's `storage_create_region`
/// [OFW-4.93 lv2_kernel a:0x80000000000aa7b0].
const KERNEL_CREATE_SC: u64 = 0x8000_0000_000A_A7B0;

/// The r5 of the kernel's open of a storage device
/// [OFW-4.93 lv2_kernel a:0x80000000000ac0fc-0x80000000000ac120].
const KERNEL_OPEN_R5: u64 = 0x8000_0000_0000_0000;

/// The laid of the game OS partition, which the kernel passes in r7.
const LAID: u64 = 0x1070_0000_0200_0001;

pub(in crate::group::storage) fn call(number: u64, pc: u64, args: &[u64]) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..args.len()].copy_from_slice(args);
    HypercallRequest {
        unit: UnitId::new(0),
        number,
        inputs,
        pc,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(41_728),
        time_base: 0,
    }
}

fn create(args: [u64; 5]) -> HypercallRequest {
    call(STORAGE_CREATE_REGION, KERNEL_CREATE_SC, &args)
}

/// A 4.93 hypervisor after the kernel's opens of the storage bus, when
/// `bus` is set, and of each device of `devices`.
pub(in crate::group::storage) fn opened(
    bus: bool,
    devices: &[u64],
    memory: &GuestMemory,
) -> Hypervisor {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    if bus {
        let open = call(OPEN_DEVICE, KERNEL_BUS_OPEN_SC, &[4, u64::MAX, 0]);
        assert_eq!(answered(hv.dispatch_with(&open, memory)).r3, 0, "bus open");
    }
    for &device in devices {
        let open = call(OPEN_DEVICE, KERNEL_OPEN_SC, &[4, device, KERNEL_OPEN_R5]);
        assert_eq!(answered(hv.dispatch_with(&open, memory)).r3, 0, "open");
    }
    hv
}

pub(in crate::group::storage) fn answered(disposition: HypercallDisposition) -> HypercallAnswer {
    match disposition {
        HypercallDisposition::Answered(answer) => answer,
        refused => panic!("{refused:?}"),
    }
}

/// lv1's `status` in r3, zero-extended as the handler returns it
/// [OFW-4.93 lv1 a:0x309240] [OFW-4.93 lv1 a:0x308F90], with r4 to r10
/// cleared.
pub(in crate::group::storage) fn status(status: i64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(zero_extended(status), []))
}

#[test]
fn each_check_gets_lv1s_status_in_lv1s_order() {
    // Each answer of a call after the kernel opened devices 0 to 4, in
    // lv1's order of checks. Device 1 holds 512-byte blocks and 0x8000
    // sectors, and its regions end at sector 0x7E00.
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(true, &[0, 1, 2, 3, 4], &memory);
    let cases: &[(&str, [u64; 5], i64)] = &[
        (
            "device 7",
            [7, 0x7E01, 1, 0, LAID],
            CREATE_REGION_NO_DEVICE_STATUS,
        ),
        (
            "device -2",
            [u64::MAX - 1, 0x7E01, 1, 0, LAID],
            CREATE_REGION_NO_DEVICE_STATUS,
        ),
        (
            "device 5, absent",
            [5, 0x7E01, 1, 0, LAID],
            CREATE_REGION_NO_DEVICE_STATUS,
        ),
        (
            "device 0",
            [0, 0x7E01, 1, 0, LAID],
            CREATE_REGION_NOT_CREATABLE_STATUS,
        ),
        (
            "device 2",
            [2, 0x7E01, 1, 0, LAID],
            CREATE_REGION_NOT_CREATABLE_STATUS,
        ),
        (
            "a start in the table",
            [1, 7, 1, 0, LAID],
            CREATE_REGION_BAD_RANGE_STATUS,
        ),
        (
            "a count past the end",
            [1, 0x7E01, 0x200, 0, LAID],
            CREATE_REGION_BAD_RANGE_STATUS,
        ),
        (
            "an r6 of 1",
            [1, 0x7E01, 1, 1, LAID],
            CREATE_REGION_BAD_RANGE_STATUS,
        ),
        (
            "an overlap on device 1",
            [1, 0x7800, 0x100, 0, LAID],
            CREATE_REGION_OVERLAP_STATUS,
        ),
        (
            "an overlap on device 3",
            [3, 0x10, 0x10, 0, LAID],
            CREATE_REGION_OVERLAP_STATUS,
        ),
    ];
    for (name, args, expected) in cases {
        assert_eq!(
            hv.dispatch_with(&create(*args), &memory),
            status(*expected),
            "{name}"
        );
    }
}

#[test]
fn a_device_that_the_partition_did_not_open_is_not_ready() {
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(false, &[3], &memory);
    assert_eq!(
        hv.dispatch_with(&create([1, 0x7E01, 1, 0, LAID]), &memory),
        status(CREATE_REGION_NOT_READY_STATUS)
    );
    assert_eq!(
        hv.dispatch_with(&create([u64::MAX, 0x7E01, 1, 0, LAID]), &memory),
        status(CREATE_REGION_NOT_READY_STATUS)
    );
    // The ready check comes before slot 42 [OFW-4.93 lv1 a:0x251AC4-0x251AF8]
    // [OFW-4.93 lv1 a:0x254A88-0x254AB4].
    assert_eq!(
        hv.dispatch_with(&create([0, 0x7E01, 1, 0, LAID]), &memory),
        status(CREATE_REGION_NOT_READY_STATUS)
    );
}

#[test]
fn a_call_past_the_checks_or_for_the_open_storage_bus_is_a_refusal() {
    // Device 4 holds one free region object, so a free gap passes the
    // manager's checks there.
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(true, &[1, 4], &memory);
    let request = create([1, 0x7E01, 1, 0, LAID]);
    assert_eq!(
        hv.dispatch_with(&request, &memory),
        TABLE_WRITE.refusal(&request)
    );
    let request = create([4, 0x7_7E01, 0x10, 0, LAID]);
    assert_eq!(
        hv.dispatch_with(&request, &memory),
        TABLE_WRITE.refusal(&request)
    );
    let request = create([u64::MAX, 0x7E01, 1, 0, LAID]);
    assert_eq!(
        hv.dispatch_with(&request, &memory),
        NOTIFICATION_DEVICE.refusal(&request)
    );
}

#[test]
fn a_call_at_an_unread_firmware_is_a_refusal() {
    let memory = GuestMemory::new(0x1000);
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.92");
    let request = create([1, 0x7E01, 1, 0, LAID]);
    assert_eq!(
        hv.dispatch_with(&request, &memory),
        UNREAD_FIRMWARE.refusal(&request)
    );
}

#[test]
fn an_answered_check_carries_no_change() {
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(true, &[1], &memory);
    let answer = answered(hv.dispatch_with(&create([1, 7, 1, 0, LAID]), &memory));
    assert!(answer.changes.is_empty());
    assert!(answer.effects.is_empty());
}
