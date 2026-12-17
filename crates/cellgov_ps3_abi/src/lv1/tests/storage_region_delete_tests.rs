use super::*;
use crate::lv1::storage_region_acl::{region_access_lists, AccessEntry, AccessList};

/// The 4.93 access lists of the device `id`.
fn device(id: u64) -> &'static DeviceAccess {
    region_access_lists("4.93")
        .and_then(|lists| lists.device(id))
        .unwrap_or_else(|| panic!("the 4.93 device {id}"))
}

const BAD_REGION: DeleteRegion = DeleteRegion::Refused(DELETE_REGION_BAD_REGION_STATUS);
const NO_REGION: DeleteRegion = DeleteRegion::Refused(DELETE_REGION_NO_REGION_STATUS);
const PROTECTED: DeleteRegion = DeleteRegion::Refused(DELETE_REGION_PROTECTED_STATUS);

/// A protection word other than [`PROTECTION_ON`].
const OFF: u64 = 0;

/// Device 1 lists 4 regions, and entry 0 of each holds the rights 3.
/// Region 1 of device 3, at sector 8, holds the rights 0xB in entry 0.
/// The entries come from `lv1_storage_get_region_acl`.
#[test]
fn delete_region_runs_the_managers_checks_in_lv1s_order() {
    let cases: &[(&str, u64, u64, u64, DeleteRegion)] = &[
        ("region -1", 1, PROTECTION_ON, u64::MAX, BAD_REGION),
        (
            "region 0 of device 1",
            1,
            PROTECTION_ON,
            0,
            DeleteRegion::Deleted,
        ),
        (
            "region 0 of device 3, whose region 1 is protected",
            3,
            PROTECTION_ON,
            0,
            DeleteRegion::Deleted,
        ),
        ("region 1 << 32", 1, PROTECTION_ON, 1 << 32, BAD_REGION),
        (
            "region 1 of device 1",
            1,
            PROTECTION_ON,
            1,
            DeleteRegion::Deleted,
        ),
        (
            "region 1 of device 3, at sector 8",
            3,
            PROTECTION_ON,
            1,
            PROTECTED,
        ),
        (
            "region 1 of device 3 while the word is off",
            3,
            OFF,
            1,
            DeleteRegion::Deleted,
        ),
        (
            "region 1 of device 3 while the word is 2",
            3,
            2,
            1,
            DeleteRegion::Deleted,
        ),
        (
            "region 2 of device 3",
            3,
            PROTECTION_ON,
            2,
            DeleteRegion::Deleted,
        ),
        (
            "region 3 of device 1, the last of its list",
            1,
            PROTECTION_ON,
            3,
            DeleteRegion::Deleted,
        ),
        (
            "region 4 of device 1, past its list",
            1,
            PROTECTION_ON,
            4,
            NO_REGION,
        ),
        (
            "region 4 of device 1 while the word is off",
            1,
            OFF,
            4,
            NO_REGION,
        ),
        (
            "region 6 of device 4, the last of its list",
            4,
            PROTECTION_ON,
            6,
            DeleteRegion::Deleted,
        ),
        (
            "region 7 of device 4, past its list",
            4,
            PROTECTION_ON,
            7,
            NO_REGION,
        ),
        ("region 8", 1, PROTECTION_ON, 8, BAD_REGION),
    ];
    for &(name, id, protection, region, expected) in cases {
        assert_eq!(
            delete_region(device(id), protection, region),
            expected,
            "{name}"
        );
    }
}

/// The check tests entry 0 only, skips the rights -1 and region 0, and
/// reads the rights of an unused entry 0 [OFW-4.93 lv1 a:0x25CAD0]
/// [OFW-4.93 lv1 a:0x25CD00-0x25CD1C]. Both regions hold the entries.
#[test]
fn the_protection_check_reads_entry_0_of_a_region_other_than_0() {
    let with = |entries: [Option<AccessEntry>; 2]| -> DeviceAccess {
        let mut list: AccessList = [None; 8];
        list[..2].copy_from_slice(&entries);
        DeviceAccess {
            id: 1,
            regions: Box::leak(Box::new([list, list])),
        }
    };
    let rights = |rights| Some(AccessEntry { laid: 1, rights });
    let cases: &[(&str, [Option<AccessEntry>; 2], u64, DeleteRegion)] = &[
        (
            "region 0, whose entry 0 holds 0x8",
            [rights(0x8), None],
            0,
            DeleteRegion::Deleted,
        ),
        (
            "region 0, whose entry 0 is unused",
            [None, None],
            0,
            DeleteRegion::Deleted,
        ),
        ("entry 0 holds 0x8", [rights(0x8), None], 1, PROTECTED),
        (
            "entry 0 holds -1",
            [rights(u64::MAX), None],
            1,
            DeleteRegion::Deleted,
        ),
        (
            "entry 0 holds 0x7",
            [rights(0x7), rights(0x8)],
            1,
            DeleteRegion::Deleted,
        ),
        (
            "entry 0 holds 0x8 << 32",
            [rights(0x8 << 32), None],
            1,
            DeleteRegion::Deleted,
        ),
        (
            "entry 0 is unused",
            [None, rights(0x8)],
            1,
            DeleteRegion::Unread,
        ),
    ];
    for (name, entries, region, expected) in cases {
        assert_eq!(
            delete_region(&with(*entries), PROTECTION_ON, *region),
            *expected,
            "{name}"
        );
    }
}

#[test]
fn no_source_gives_the_delete_state_at_an_unread_firmware() {
    assert!(delete_region_handler("4.92").is_none());
    assert!(protection_word("4.92").is_none());
}
