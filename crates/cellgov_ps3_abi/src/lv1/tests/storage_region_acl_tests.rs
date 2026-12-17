use super::*;
use crate::lv1::storage::STORAGE_NOTIFICATION_DEVICE_ID;
use crate::lv1::storage_region::{
    region_managers, RegionCreation, CREATE_REGION_POLICY_COMMAND, CREATE_REGION_POLICY_INDEX,
    CREATE_REGION_POLICY_RIGHT,
};
use crate::lv1::storage_region_acl_set::{
    SET_REGION_ACL_POLICY_COMMAND, SET_REGION_ACL_POLICY_INDEX, SET_REGION_ACL_POLICY_RIGHT,
};
use crate::lv1::storage_region_delete::{
    DELETE_REGION_POLICY_COMMAND, DELETE_REGION_POLICY_INDEX, DELETE_REGION_POLICY_RIGHT,
};

/// The notification device, whose region list is empty.
const NOTIFICATION: DeviceAccess = DeviceAccess {
    id: STORAGE_NOTIFICATION_DEVICE_ID,
    regions: &[],
};

/// The 4.93 access lists of the device `id`.
fn device(id: u64) -> &'static DeviceAccess {
    if id == STORAGE_NOTIFICATION_DEVICE_ID {
        return &NOTIFICATION;
    }
    region_access_lists("4.93")
        .and_then(|lists| lists.device(id))
        .unwrap_or_else(|| panic!("the 4.93 device {id}"))
}

const BAD_REGION: RegionAcl = RegionAcl::Refused(REGION_ACL_BAD_REGION_STATUS);
const NO_ENTRY: RegionAcl = RegionAcl::Refused(REGION_ACL_NO_ENTRY_STATUS);

/// Device 1 lists 4 regions. Its region 1 uses entry 0 only, and its
/// region 2 uses all 8 entries. lv1 compares all 64 bits of the region
/// id and the entry index [OFW-4.93 lv1 a:0x25B54C]
/// [OFW-4.93 lv1 a:0x25D480]. For an empty list, lv1 loads 0 from the
/// zero head [OFW-4.93 lv1 a:0x25B564-0x25B5A0], as `empty_list.tsv` of
/// the console capture shows.
#[test]
fn region_acl_runs_the_managers_checks_in_lv1s_order() {
    let cases: &[(&str, u64, [u64; 2], RegionAcl)] = &[
        (
            "region 0, entry 0",
            1,
            [0, 0],
            RegionAcl::Entry(AccessEntry {
                laid: 0x1070_0000_0100_0001,
                rights: 3,
            }),
        ),
        ("region 0, entry 2^32", 1, [0, 1 << 32], NO_ENTRY),
        ("region 1, an unused entry", 1, [1, 1], NO_ENTRY),
        (
            "region 2, the game OS entry",
            1,
            [2, 1],
            RegionAcl::Entry(AccessEntry {
                laid: 0x1070_0000_0200_0001,
                rights: 3,
            }),
        ),
        (
            "region 2, a used blank entry",
            1,
            [2, 7],
            RegionAcl::Entry(AccessEntry { laid: 0, rights: 0 }),
        ),
        ("region 2, entry 8", 1, [2, 8], NO_ENTRY),
        ("region 2, entry -1", 1, [2, u64::MAX], NO_ENTRY),
        (
            "region 3, the last of the list",
            1,
            [3, 1],
            RegionAcl::Entry(AccessEntry {
                laid: 0x1070_0000_0200_0001,
                rights: 3,
            }),
        ),
        ("region 4, past the list", 1, [4, 0], NO_ENTRY),
        ("region 7, past the list", 1, [7, 0], NO_ENTRY),
        ("region 8, an entry of 8", 1, [8, 8], BAD_REGION),
        ("region 2^32", 1, [1 << 32, 0], BAD_REGION),
        ("region -1", 1, [u64::MAX, 0], BAD_REGION),
        (
            "device 3, the region at sector 8",
            3,
            [1, 0],
            RegionAcl::Entry(AccessEntry {
                laid: 0x1070_0000_0100_0001,
                rights: 0xB,
            }),
        ),
        ("device 4, region 7", 4, [7, 0], NO_ENTRY),
        ("an empty list, region 0", u64::MAX, [0, 0], NO_ENTRY),
        ("an empty list, region 7", u64::MAX, [7, 0], NO_ENTRY),
        ("an empty list, region 8", u64::MAX, [8, 0], BAD_REGION),
    ];
    for &(name, id, [region, index], expected) in cases {
        assert_eq!(region_acl(device(id), region, index), expected, "{name}");
    }
}

#[test]
fn each_device_with_a_region_manager_has_an_access_list_per_region() {
    let managers = region_managers("4.93").expect("the 4.93 managers");
    let lists = region_access_lists("4.93").expect("the 4.93 access lists");
    let with_manager: Vec<u64> = managers
        .devices
        .iter()
        .filter(|device| matches!(device.creation, RegionCreation::Manager(_)))
        .map(|device| device.id)
        .collect();
    let listed: Vec<u64> = lists.devices.iter().map(|device| device.id).collect();
    assert_eq!(listed, with_manager);
    for access in lists.devices {
        let Some(RegionCreation::Manager(manager)) =
            managers.device(access.id).map(|device| device.creation)
        else {
            panic!("device {} has no manager", access.id);
        };
        assert_eq!(
            access.regions.len(),
            manager.regions.len(),
            "device {}",
            access.id
        );
    }
}

/// The capture of `storage_create_region` decides this query for the
/// game OS partition.
#[test]
fn the_policy_query_is_the_query_of_storage_create_region() {
    let cases: &[(&str, [u64; 3])] = &[
        (
            "delete",
            [
                DELETE_REGION_POLICY_INDEX,
                DELETE_REGION_POLICY_COMMAND,
                DELETE_REGION_POLICY_RIGHT,
            ],
        ),
        (
            "get",
            [
                REGION_ACL_POLICY_INDEX,
                REGION_ACL_POLICY_COMMAND,
                REGION_ACL_POLICY_RIGHT,
            ],
        ),
        (
            "set",
            [
                SET_REGION_ACL_POLICY_INDEX,
                SET_REGION_ACL_POLICY_COMMAND,
                SET_REGION_ACL_POLICY_RIGHT,
            ],
        ),
    ];
    for &(name, query) in cases {
        assert_eq!(
            query,
            [
                CREATE_REGION_POLICY_INDEX,
                CREATE_REGION_POLICY_COMMAND,
                CREATE_REGION_POLICY_RIGHT
            ],
            "{name}"
        );
    }
}

#[test]
fn no_source_gives_the_access_lists_at_an_unread_firmware() {
    assert!(region_access_lists("4.92").is_none());
    assert!(region_acl_handler("4.92").is_none());
}
