use super::*;
use crate::answer::HypercallAnswer;
use crate::group::storage::region::tests::{call, opened, status};
use crate::Hypervisor;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::STORAGE_GET_REGION_ACL;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv1::storage_region_delete::{
    DELETE_REGION_BAD_REGION_STATUS, DELETE_REGION_NO_REGION_STATUS, DELETE_REGION_PROTECTED_STATUS,
};

/// The `sc` of the kernel's `storage_delete_region`
/// [OFW-4.93 lv2_kernel a:0x80000000000aafe0].
const KERNEL_DELETE_SC: u64 = 0x8000_0000_000A_AFE0;

/// The `sc` of the kernel's `storage_get_region_acl`
/// [OFW-4.93 lv2_kernel a:0x80000000000a80c8].
const KERNEL_GET_SC: u64 = 0x8000_0000_000A_80C8;

/// The `ss.laid` value of the game OS partition.
const GAME_OS: u64 = 0x1070_0000_0200_0001;

/// The `ss.laid` value that entry 0 of region 1 of device 3 names.
const FIRST: u64 = 0x1070_0000_0100_0001;

fn delete(args: [u64; 2]) -> HypercallRequest {
    call(STORAGE_DELETE_REGION, KERNEL_DELETE_SC, &args)
}

fn get(args: [u64; 3]) -> HypercallRequest {
    call(STORAGE_GET_REGION_ACL, KERNEL_GET_SC, &args)
}

/// Each answer of a call after the kernel opened devices 0 to 4, in
/// lv1's order of checks. The regions come from the capture
/// `lv1_storage_get_region_acl`, and the protection word from
/// `lv1_storage_delete_region`. lv1 compares all 64 bits of r3 and r4
/// [OFW-4.93 lv1 a:0x25191C-0x251954] [OFW-4.93 lv1 a:0x25CA8C].
#[test]
fn each_check_of_a_delete_gets_lv1s_answer_in_lv1s_order() {
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(true, &[0, 1, 2, 3, 4], &memory);
    let cases: &[(&str, [u64; 2], i64)] = &[
        ("device 7", [7, 1], CREATE_REGION_NO_DEVICE_STATUS),
        (
            "device 0xFFFFFFFF, a 32-bit -1",
            [0xFFFF_FFFF, 1],
            CREATE_REGION_NO_DEVICE_STATUS,
        ),
        ("device 5, absent", [5, 1], CREATE_REGION_NO_DEVICE_STATUS),
        ("device 0", [0, 1], DELETE_REGION_NOT_ACCESSIBLE_STATUS),
        ("device 2", [2, 9], DELETE_REGION_NOT_ACCESSIBLE_STATUS),
        (
            "region 8 of device 1",
            [1, 8],
            DELETE_REGION_BAD_REGION_STATUS,
        ),
        (
            "region 1 << 32 of device 1",
            [1, 1 << 32],
            DELETE_REGION_BAD_REGION_STATUS,
        ),
        (
            "region 4 of device 1, past its list",
            [1, 4],
            DELETE_REGION_NO_REGION_STATUS,
        ),
        (
            "region 7 of device 4, past its list",
            [4, 7],
            DELETE_REGION_NO_REGION_STATUS,
        ),
        (
            "region 1 of device 3, whose entry 0 holds the right 0x8",
            [3, 1],
            DELETE_REGION_PROTECTED_STATUS,
        ),
    ];
    for &(name, args, expected) in cases {
        assert_eq!(
            hv.dispatch_with(&delete(args), &memory),
            status(expected),
            "{name}"
        );
    }
}

#[test]
fn a_delete_on_a_device_that_the_partition_did_not_open_is_not_ready() {
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(false, &[3], &memory);
    // The ready check comes before slot 42 [OFW-4.93 lv1 a:0x251970-0x2519A4]
    // [OFW-4.93 lv1 a:0x254958-0x254978].
    let cases: &[(&str, [u64; 2], i64)] = &[
        ("device 0", [0, 1], CREATE_REGION_NOT_READY_STATUS),
        ("device 1", [1, 1], CREATE_REGION_NOT_READY_STATUS),
        (
            "the closed storage bus",
            [u64::MAX, 1],
            CREATE_REGION_NOT_READY_STATUS,
        ),
        (
            "region 8 of device 3",
            [3, 8],
            DELETE_REGION_BAD_REGION_STATUS,
        ),
    ];
    for &(name, args, expected) in cases {
        assert_eq!(
            hv.dispatch_with(&delete(args), &memory),
            status(expected),
            "{name}"
        );
    }
}

/// Each call is a named refusal, and no later get sees a change.
#[test]
fn a_delete_that_passes_each_check_or_is_unsourced_is_a_refusal_that_keeps_the_region() {
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(true, &[1, 3, 4], &memory);
    let cases: &[(&str, [u64; 2], UnmodelledError)] = &[
        ("the open storage bus", [u64::MAX, 1], NOTIFICATION_DEVICE),
        ("region 0 of device 1", [1, 0], TABLE_WRITE),
        ("region 0 of device 3", [3, 0], TABLE_WRITE),
        ("region 2 of device 1", [1, 2], TABLE_WRITE),
        ("region 2 of device 3", [3, 2], TABLE_WRITE),
        (
            "region 6 of device 4, the last of its list",
            [4, 6],
            TABLE_WRITE,
        ),
    ];
    for (name, args, refusal) in cases {
        let request = delete(*args);
        assert_eq!(
            hv.dispatch_with(&request, &memory),
            refusal.refusal(&request),
            "{name}"
        );
    }
    let entry = |laid, rights| {
        HypercallDisposition::Answered(HypercallAnswer::lv1_status(
            zero_extended(LV1_SUCCESS),
            [laid, rights],
        ))
    };
    let kept: &[(&str, [u64; 3], HypercallDisposition)] = &[
        ("region 1 of device 3", [3, 1, 0], entry(FIRST, 0xB)),
        ("region 2 of device 1", [1, 2, 1], entry(GAME_OS, 3)),
        ("region 2 of device 3", [3, 2, 0], entry(GAME_OS, 3)),
        ("region 6 of device 4", [4, 6, 0], entry(FIRST, 3)),
    ];
    for (name, args, expected) in kept {
        assert_eq!(hv.dispatch_with(&get(*args), &memory), *expected, "{name}");
    }
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.92");
    let request = delete([1, 1]);
    assert_eq!(
        hv.dispatch_with(&request, &memory),
        UNREAD_FIRMWARE.refusal(&request)
    );
}
