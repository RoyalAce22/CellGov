use super::*;
use crate::group::storage::region::tests::{answered, call, opened, status};
use crate::Hypervisor;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::storage_region_acl::{
    REGION_ACL_BAD_REGION_STATUS, REGION_ACL_NO_ENTRY_STATUS,
};

/// The `sc` of the kernel's `storage_get_region_acl`
/// [OFW-4.93 lv2_kernel a:0x80000000000a80c8].
const KERNEL_ACL_SC: u64 = 0x8000_0000_000A_80C8;

/// The `ss.laid` value of the game OS partition.
const GAME_OS: u64 = 0x1070_0000_0200_0001;

/// The `ss.laid` value of entry 0 of each device's region 0.
const FIRST: u64 = 0x1070_0000_0100_0001;

fn acl(args: [u64; 3]) -> HypercallRequest {
    call(STORAGE_GET_REGION_ACL, KERNEL_ACL_SC, &args)
}

/// lv1's 0 in r3, with the entry's `ss.laid` value in r4 and its rights
/// in r5 [OFW-4.93 lv1 a:0x25D4A0-0x25D4AC].
fn entry(laid: u64, rights: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(
        zero_extended(LV1_SUCCESS),
        [laid, rights],
    ))
}

#[test]
fn each_check_and_each_entry_gets_lv1s_answer_in_lv1s_order() {
    // Each answer of a call after the kernel opened devices 0 to 4, in
    // lv1's order of checks. The entries come from the capture
    // `lv1_storage_get_region_acl`. lv1 compares all 64 bits of r3, r4
    // and r5 [OFW-4.93 lv1 a:0x251654-0x251688] [OFW-4.93 lv1 a:0x25B54C]
    // [OFW-4.93 lv1 a:0x25D480].
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(true, &[0, 1, 2, 3, 4], &memory);
    let cases: &[(&str, [u64; 3], HypercallDisposition)] = &[
        (
            "device 7",
            [7, 0, 0],
            status(CREATE_REGION_NO_DEVICE_STATUS),
        ),
        (
            "device -2",
            [u64::MAX - 1, 0, 0],
            status(CREATE_REGION_NO_DEVICE_STATUS),
        ),
        (
            "device 0xFFFFFFFF, a 32-bit -1",
            [0xFFFF_FFFF, 0, 0],
            status(CREATE_REGION_NO_DEVICE_STATUS),
        ),
        (
            "device 5, absent",
            [5, 0, 0],
            status(CREATE_REGION_NO_DEVICE_STATUS),
        ),
        (
            "device 0",
            [0, 0, 0],
            status(REGION_ACL_NOT_ACCESSIBLE_STATUS),
        ),
        (
            "device 2",
            [2, 0, 0],
            status(REGION_ACL_NOT_ACCESSIBLE_STATUS),
        ),
        (
            "region 8 of device 1",
            [1, 8, 0],
            status(REGION_ACL_BAD_REGION_STATUS),
        ),
        (
            "region 1 << 32 of device 1",
            [1, 1 << 32, 0],
            status(REGION_ACL_BAD_REGION_STATUS),
        ),
        (
            "region 4 of device 1, past its list",
            [1, 4, 0],
            status(REGION_ACL_NO_ENTRY_STATUS),
        ),
        (
            "an unused entry of region 1 of device 1",
            [1, 1, 1],
            status(REGION_ACL_NO_ENTRY_STATUS),
        ),
        (
            "entry 8 of region 2 of device 1",
            [1, 2, 8],
            status(REGION_ACL_NO_ENTRY_STATUS),
        ),
        (
            "entry 1 << 32 of region 0 of device 1",
            [1, 0, 1 << 32],
            status(REGION_ACL_NO_ENTRY_STATUS),
        ),
        (
            "entry 0 of region 0 of device 1",
            [1, 0, 0],
            entry(FIRST, 3),
        ),
        (
            "the game OS entry of region 2 of device 1",
            [1, 2, 1],
            entry(GAME_OS, 3),
        ),
        ("a used blank entry", [1, 2, 7], entry(0, 0)),
        (
            "the region of device 3 at sector 8",
            [3, 1, 0],
            entry(FIRST, 0xB),
        ),
        (
            "entry 2 of region 2 of device 4",
            [4, 2, 2],
            entry(0x1020_0000_0300_0001, 1),
        ),
        (
            "entry 2 of region 5 of device 4",
            [4, 5, 2],
            entry(0x1080_0000_0400_0001, 3),
        ),
    ];
    for (name, args, expected) in cases {
        assert_eq!(hv.dispatch_with(&acl(*args), &memory), *expected, "{name}");
    }
}

#[test]
fn a_device_that_the_partition_did_not_open_is_not_ready() {
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(false, &[3], &memory);
    assert_eq!(
        hv.dispatch_with(&acl([1, 0, 0]), &memory),
        status(CREATE_REGION_NOT_READY_STATUS)
    );
    assert_eq!(
        hv.dispatch_with(&acl([u64::MAX, 0, 0]), &memory),
        status(CREATE_REGION_NOT_READY_STATUS)
    );
    // The ready check comes before slot 42 [OFW-4.93 lv1 a:0x251654-0x251748]
    // [OFW-4.93 lv1 a:0x2538EC-0x253928].
    assert_eq!(
        hv.dispatch_with(&acl([0, 0, 0]), &memory),
        status(CREATE_REGION_NOT_READY_STATUS)
    );
    assert_eq!(hv.dispatch_with(&acl([3, 0, 0]), &memory), entry(FIRST, 3));
}

#[test]
fn a_call_for_the_open_storage_bus_or_at_an_unread_firmware_is_a_refusal() {
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(true, &[1], &memory);
    let request = acl([u64::MAX, 0, 0]);
    assert_eq!(
        hv.dispatch_with(&request, &memory),
        NOTIFICATION_DEVICE.refusal(&request)
    );
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.92");
    let request = acl([1, 0, 0]);
    assert_eq!(
        hv.dispatch_with(&request, &memory),
        UNREAD_FIRMWARE.refusal(&request)
    );
}

#[test]
fn an_answered_entry_carries_no_change() {
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(true, &[1], &memory);
    let answer = answered(hv.dispatch_with(&acl([1, 2, 1]), &memory));
    assert!(answer.changes.is_empty());
    assert!(answer.effects.is_empty());
}
