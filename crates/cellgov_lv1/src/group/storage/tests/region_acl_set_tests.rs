use super::*;
use crate::answer::HypercallAnswer;
use crate::group::storage::region::tests::{call, opened, status};
use crate::Hypervisor;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::STORAGE_GET_REGION_ACL;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv1::storage_region_acl::REGION_ACL_NO_ENTRY_STATUS;
use cellgov_ps3_abi::lv1::storage_region_acl_set::{
    SET_REGION_ACL_BAD_REGION_STATUS, SET_REGION_ACL_NO_ENTRY_STATUS,
    SET_REGION_ACL_NO_FREE_ENTRY_STATUS, SET_REGION_ACL_NO_REGION_STATUS,
};

/// The `sc` of the kernel's `storage_set_region_acl`
/// [OFW-4.93 lv2_kernel a:0x80000000000ad2a4].
const KERNEL_SET_SC: u64 = 0x8000_0000_000A_D2A4;

/// The `sc` of the kernel's `storage_get_region_acl`
/// [OFW-4.93 lv2_kernel a:0x80000000000a80c8].
const KERNEL_GET_SC: u64 = 0x8000_0000_000A_80C8;

/// The `ss.laid` value of the game OS partition.
const GAME_OS: u64 = 0x1070_0000_0200_0001;

/// An `ss.laid` value that no captured entry names.
const OTHER: u64 = 0x1050_0000_0500_0001;

fn set(args: [u64; 4]) -> HypercallRequest {
    call(STORAGE_SET_REGION_ACL, KERNEL_SET_SC, &args)
}

fn get(args: [u64; 3]) -> HypercallRequest {
    call(STORAGE_GET_REGION_ACL, KERNEL_GET_SC, &args)
}

/// Each answer of a call after the kernel opened devices 0 to 4, in
/// lv1's order of checks. The access entries come from the capture
/// `lv1_storage_get_region_acl`. lv1 compares all 64 bits of r3 to r6
/// [OFW-4.93 lv1 a:0x2517B8-0x2517EC] [OFW-4.93 lv1 a:0x25B3F8]
/// [OFW-4.93 lv1 a:0x25B47C] [OFW-4.93 lv1 a:0x25D4E0].
#[test]
fn each_check_of_a_set_gets_lv1s_answer_in_lv1s_order() {
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(true, &[0, 1, 2, 3, 4], &memory);
    let cases: &[(&str, [u64; 4], i64)] = &[
        (
            "device 7",
            [7, 1, GAME_OS, 3],
            CREATE_REGION_NO_DEVICE_STATUS,
        ),
        (
            "device 0xFFFFFFFF, a 32-bit -1",
            [0xFFFF_FFFF, 1, GAME_OS, 3],
            CREATE_REGION_NO_DEVICE_STATUS,
        ),
        (
            "device 5, absent",
            [5, 1, GAME_OS, 3],
            CREATE_REGION_NO_DEVICE_STATUS,
        ),
        (
            "device 0",
            [0, 1, GAME_OS, 3],
            SET_REGION_ACL_NOT_ACCESSIBLE_STATUS,
        ),
        (
            "device 2",
            [2, 9, GAME_OS, 3],
            SET_REGION_ACL_NOT_ACCESSIBLE_STATUS,
        ),
        (
            "region 0 of device 1",
            [1, 0, GAME_OS, 3],
            SET_REGION_ACL_BAD_REGION_STATUS,
        ),
        (
            "region 8 of device 1",
            [1, 8, GAME_OS, 3],
            SET_REGION_ACL_BAD_REGION_STATUS,
        ),
        (
            "region 1 << 32 of device 1",
            [1, 1 << 32, GAME_OS, 3],
            SET_REGION_ACL_BAD_REGION_STATUS,
        ),
        (
            "region 4 of device 1, past its list",
            [1, 4, GAME_OS, 3],
            SET_REGION_ACL_NO_REGION_STATUS,
        ),
        (
            "a removal of a value that region 1 of device 1 does not name",
            [1, 1, OTHER, 0],
            SET_REGION_ACL_NO_ENTRY_STATUS,
        ),
        (
            "a new value for region 2 of device 1, with no unused entry",
            [1, 2, OTHER, 3],
            SET_REGION_ACL_NO_FREE_ENTRY_STATUS,
        ),
        (
            "a new value for region 2 of device 4, with no unused entry",
            [4, 2, OTHER, 1],
            SET_REGION_ACL_NO_FREE_ENTRY_STATUS,
        ),
    ];
    for &(name, args, expected) in cases {
        assert_eq!(
            hv.dispatch_with(&set(args), &memory),
            status(expected),
            "{name}"
        );
    }
}

#[test]
fn a_set_on_a_device_that_the_partition_did_not_open_is_not_ready() {
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(false, &[3], &memory);
    // The ready check comes before slot 42 [OFW-4.93 lv1 a:0x251838-0x251850]
    // [OFW-4.93 lv1 a:0x254118-0x254150].
    assert_eq!(
        hv.dispatch_with(&set([0, 1, GAME_OS, 3]), &memory),
        status(CREATE_REGION_NOT_READY_STATUS)
    );
    assert_eq!(
        hv.dispatch_with(&set([1, 1, GAME_OS, 3]), &memory),
        status(CREATE_REGION_NOT_READY_STATUS)
    );
    assert_eq!(
        hv.dispatch_with(&set([u64::MAX, 1, GAME_OS, 3]), &memory),
        status(CREATE_REGION_NOT_READY_STATUS)
    );
    assert_eq!(
        hv.dispatch_with(&set([3, 0, GAME_OS, 3]), &memory),
        status(SET_REGION_ACL_BAD_REGION_STATUS)
    );
}

/// Each call is a named refusal, and no later get sees a change.
#[test]
fn a_set_that_passes_each_check_or_is_unsourced_is_a_refusal_that_changes_no_entry() {
    let memory = GuestMemory::new(0x1000);
    let mut hv = opened(true, &[1, 3], &memory);
    let cases: &[(&str, [u64; 4], UnmodelledError)] = &[
        (
            "the open storage bus",
            [u64::MAX, 1, GAME_OS, 3],
            NOTIFICATION_DEVICE,
        ),
        ("new rights for an entry", [1, 2, GAME_OS, 1], TABLE_WRITE),
        ("a removal of an entry", [1, 2, GAME_OS, 0], TABLE_WRITE),
        (
            "a new value into an unused entry",
            [1, 1, OTHER, 3],
            TABLE_WRITE,
        ),
        (
            "the region of device 3 at sector 8",
            [3, 1, GAME_OS, 0xB],
            TABLE_WRITE,
        ),
    ];
    for (name, args, refusal) in cases {
        let request = set(*args);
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
    assert_eq!(
        hv.dispatch_with(&get([1, 2, 1]), &memory),
        entry(GAME_OS, 3)
    );
    assert_eq!(
        hv.dispatch_with(&get([1, 1, 1]), &memory),
        status(REGION_ACL_NO_ENTRY_STATUS)
    );
    assert_eq!(
        hv.dispatch_with(&get([3, 1, 1]), &memory),
        entry(GAME_OS, 3)
    );
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.92");
    let request = set([1, 1, GAME_OS, 3]);
    assert_eq!(
        hv.dispatch_with(&request, &memory),
        UNREAD_FIRMWARE.refusal(&request)
    );
}
