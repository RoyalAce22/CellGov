use super::*;
use crate::lv1::storage_region_acl::region_access_lists;

/// The 4.93 access lists of the device `id`.
fn device(id: u64) -> &'static DeviceAccess {
    region_access_lists("4.93")
        .and_then(|lists| lists.device(id))
        .unwrap_or_else(|| panic!("the 4.93 device {id}"))
}

const BAD_REGION: SetRegionAcl = SetRegionAcl::Refused(SET_REGION_ACL_BAD_REGION_STATUS);
const NO_REGION: SetRegionAcl = SetRegionAcl::Refused(SET_REGION_ACL_NO_REGION_STATUS);
const NO_ENTRY: SetRegionAcl = SetRegionAcl::Refused(SET_REGION_ACL_NO_ENTRY_STATUS);
const NO_FREE: SetRegionAcl = SetRegionAcl::Refused(SET_REGION_ACL_NO_FREE_ENTRY_STATUS);

/// The `ss.laid` value of the game OS partition.
const GAME_OS: u64 = 0x1070_0000_0200_0001;

/// An `ss.laid` value that no captured entry names.
const OTHER: u64 = 0x1050_0000_0500_0001;

#[test]
fn set_region_acl_runs_the_managers_checks_in_lv1s_order() {
    // The `lv1_storage_get_region_acl` capture shows four regions for device 1.
    // Region 1 uses entry 0 alone. Regions 2 and 3 use all eight entries.
    // Six entries in each of those regions are blank.
    let cases: &[(&str, u64, [u64; 3], SetRegionAcl)] = &[
        (
            "region 0, which the call never changes",
            1,
            [0, GAME_OS, 3],
            BAD_REGION,
        ),
        (
            "region 1, a new value into an unused entry",
            1,
            [1, OTHER, 3],
            SetRegionAcl::Changed,
        ),
        (
            "region 1, a removal of a value it does not name",
            1,
            [1, OTHER, 0],
            NO_ENTRY,
        ),
        (
            "region 2, new rights for the game OS entry",
            1,
            [2, GAME_OS, 1],
            SetRegionAcl::Changed,
        ),
        (
            "region 2, a removal of the game OS entry",
            1,
            [2, GAME_OS, 0],
            SetRegionAcl::Changed,
        ),
        (
            "region 2, a new value with no unused entry",
            1,
            [2, OTHER, 3],
            NO_FREE,
        ),
        (
            "region 2, the value 0 of a used blank entry",
            1,
            [2, 0, 3],
            SetRegionAcl::Changed,
        ),
        (
            "region 2, a new value whose low word is the game OS value",
            1,
            [2, GAME_OS & 0xFFFF_FFFF, 3],
            NO_FREE,
        ),
        (
            "region 2, rights 1 << 32 are not 0",
            1,
            [2, OTHER, 1 << 32],
            NO_FREE,
        ),
        (
            "region 3, the last of the list",
            1,
            [3, GAME_OS, 0],
            SetRegionAcl::Changed,
        ),
        ("region 4, past the list", 1, [4, GAME_OS, 3], NO_REGION),
        ("region 7, past the list", 1, [7, GAME_OS, 3], NO_REGION),
        ("region 8", 1, [8, GAME_OS, 3], BAD_REGION),
        ("region 1 << 32", 1, [1 << 32, GAME_OS, 3], BAD_REGION),
        ("region -1", 1, [u64::MAX, GAME_OS, 3], BAD_REGION),
        (
            "device 3, the region at sector 8",
            3,
            [1, GAME_OS, 3],
            SetRegionAcl::Changed,
        ),
        (
            "device 4, region 6, the last of its list",
            4,
            [6, OTHER, 0],
            NO_ENTRY,
        ),
        (
            "device 4, region 7, past its list",
            4,
            [7, OTHER, 3],
            NO_REGION,
        ),
    ];
    for &(name, id, [region, laid, rights], expected) in cases {
        assert_eq!(
            set_region_acl(device(id), region, laid, rights),
            expected,
            "{name}"
        );
    }
}

#[test]
fn no_lv1_read_shows_the_set_handler_at_an_unread_firmware() {
    assert!(set_region_acl_handler("4.92").is_none());
}
