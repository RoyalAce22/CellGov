use super::*;

/// The 4.93 manager of the device `id`.
fn manager(id: u64) -> RegionManager {
    let device = region_managers("4.93")
        .and_then(|managers| managers.device(id))
        .unwrap_or_else(|| panic!("the 4.93 device {id}"));
    match device.creation {
        RegionCreation::Manager(manager) => manager,
        RegionCreation::Refused => panic!("device {id} takes no region"),
    }
}

const BAD_RANGE: CreateCheck = CreateCheck::Refused(CREATE_REGION_BAD_RANGE_STATUS);
const NO_FREE: CreateCheck = CreateCheck::Refused(CREATE_REGION_NO_FREE_REGION_STATUS);
const OVERLAP: CreateCheck = CreateCheck::Refused(CREATE_REGION_OVERLAP_STATUS);

/// Device 1 has 512-byte blocks, so its region table holds sectors 0 to
/// 7. Its regions cover sectors 8 to 0x77FF, 0x7900 to 0x79FF and 0x7A00
/// to 0x7DFF of 0x8000.
#[test]
fn create_check_runs_the_managers_checks_in_lv1s_order() {
    let device_1 = manager(1);
    let device_4 = manager(4);
    let no_free = RegionManager {
        free: 0,
        ..device_1
    };
    let cases: &[(&str, RegionManager, [u64; 3], CreateCheck)] = &[
        (
            "a free gap",
            device_1,
            [0x7E01, 0x100, 0],
            CreateCheck::Passed,
        ),
        (
            "a count of 0 in a gap",
            device_1,
            [0x7E01, 0, 0],
            CreateCheck::Passed,
        ),
        (
            "a gap that ends at the device's end",
            device_1,
            [0x7E01, 0x1FF, 0],
            CreateCheck::Passed,
        ),
        (
            "a start in the region table",
            device_1,
            [7, 1, 0],
            BAD_RANGE,
        ),
        (
            "a start at the region table's end passes the range check",
            device_1,
            [8, 1, 0],
            OVERLAP,
        ),
        (
            "a start at the device's end",
            device_1,
            [0x8000, 0, 0],
            BAD_RANGE,
        ),
        (
            "a count past the device's end",
            device_1,
            [0x7E01, 0x200, 0],
            BAD_RANGE,
        ),
        (
            "an r6 other than 0",
            device_1,
            [0x7E01, 0x100, 1],
            BAD_RANGE,
        ),
        (
            "a bad range with no free object",
            no_free,
            [7, 1, 0],
            BAD_RANGE,
        ),
        (
            "no free region object",
            no_free,
            [0x7E01, 0x100, 0],
            NO_FREE,
        ),
        (
            "no free region object and an overlap",
            no_free,
            [0x10, 0x10, 0],
            NO_FREE,
        ),
        ("a region in a region", device_1, [0x10, 0x10, 0], OVERLAP),
        (
            "a region that ends at the next region's start",
            device_1,
            [0x7800, 0x100, 0],
            OVERLAP,
        ),
        (
            "a region that starts at a region's end",
            device_1,
            [0x7E00, 0x100, 0],
            CreateCheck::Passed,
        ),
        (
            "the gap after the last region of device 4",
            device_4,
            [0x7_7E01, 0x10, 0],
            CreateCheck::Passed,
        ),
    ];
    for (name, manager, [start, size, r6], expected) in cases {
        assert_eq!(
            create_check(manager, 0x200, *start, *size, *r6),
            *expected,
            "{name}"
        );
    }
}

#[test]
fn create_check_is_unread_for_a_block_size_of_0_or_an_empty_list() {
    let device_1 = manager(1);
    let empty = RegionManager {
        regions: &[],
        ..device_1
    };
    assert_eq!(
        create_check(&device_1, 0, 0x7E01, 1, 0),
        CreateCheck::Unread
    );
    assert_eq!(
        create_check(&empty, 0x200, 0x7E01, 1, 0),
        CreateCheck::Unread
    );
}

/// The end of a region is a sum that wraps.
#[test]
fn regions_overlap_wraps_each_end() {
    let old = ManagedRegion {
        start: 0x100,
        size: 0x10,
    };
    let wrapping = ManagedRegion {
        start: 0x200,
        size: u64::MAX,
    };
    assert!(!regions_overlap(wrapping, old));
    let wrapping_old = ManagedRegion {
        start: u64::MAX - 0x10,
        size: 0x20,
    };
    assert!(!regions_overlap(
        ManagedRegion {
            start: u64::MAX - 8,
            size: 1
        },
        wrapping_old
    ));
    assert!(regions_overlap(
        ManagedRegion {
            start: 0xF0,
            size: 0x10
        },
        old
    ));
    assert!(!regions_overlap(
        ManagedRegion {
            start: 0xEF,
            size: 0x10
        },
        old
    ));
    assert!(!regions_overlap(
        ManagedRegion {
            start: 0x110,
            size: 1
        },
        old
    ));
}

#[test]
fn slot_42_refuses_devices_0_and_2_and_the_others_take_a_region() {
    let managers = region_managers("4.93").expect("the 4.93 managers");
    let refused: Vec<u64> = managers
        .devices
        .iter()
        .filter(|device| device.creation == RegionCreation::Refused)
        .map(|device| device.id)
        .collect();
    assert_eq!(refused, [0, 2]);
    assert!(region_managers("4.92").is_none());
}
