use super::*;
use crate::lv1::storage_region::{region_managers, RegionCreation};
use crate::lv1::storage_region_acl::{
    region_access_lists, AccessEntry, AccessList, ACCESS_ENTRIES, GAME_OS,
};
use crate::lv1::storage_registration::registration;

fn device(id: u64) -> (&'static StorageDevice, &'static DeviceAccess) {
    registration("4.93")
        .and_then(|table| table.device(id))
        .zip(region_access_lists("4.93").and_then(|lists| lists.device(id)))
        .unwrap_or_else(|| panic!("the 4.93 device {id}"))
}

#[test]
fn a_read_runs_the_read_methods_checks_in_lv1s_order() {
    const NO_REGION: DeviceTransferCheck = DeviceTransferCheck::Refused(-6);
    const DENIED: DeviceTransferCheck = DeviceTransferCheck::Refused(-4);
    const BAD: DeviceTransferCheck = DeviceTransferCheck::Refused(-17);
    const OK: DeviceTransferCheck = DeviceTransferCheck::Accepted;
    // The registration capture gives region 2 of the flash device 0x63E00
    // sectors, and region 2 of the disk 0x3FFFF8 sectors.
    // Each row: the device, then the region, the start, the count, the
    // flags and the answer.
    let rows: &[(u64, [u64; 4], DeviceTransferCheck)] = &[
        // Region 2 of the disk is the region at index 3 of lv1's list.
        (DISK_DEVICE_ID, [2, 0x3F_FFF7, 1, 0], OK),
        (DISK_DEVICE_ID, [3, 0, 1, 0], NO_REGION),
        (FLASH_DEVICE_ID, [0, 0, 1, 0], DENIED),
        (FLASH_DEVICE_ID, [6, 0, 1, 4], DENIED),
        (FLASH_DEVICE_ID, [0, 0, 1, 2], OK),
        (FLASH_DEVICE_ID, [2, 0, 0, 0], OK),
        (FLASH_DEVICE_ID, [2, 0, 1, 0], OK),
        (FLASH_DEVICE_ID, [2, 0, 1, 1], BAD),
        (FLASH_DEVICE_ID, [2, 0, 1, 1 << 3], BAD),
        (FLASH_DEVICE_ID, [2, 0, 1, 1 << 4], BAD),
        (FLASH_DEVICE_ID, [2, 0, 1, 1 << 23], BAD),
        (FLASH_DEVICE_ID, [2, 0, 1, 1 << 33], BAD),
        (FLASH_DEVICE_ID, [2, 0, 1, 0xFF00_0026], OK),
        (FLASH_DEVICE_ID, [2, 0, 0x6_3E00, 0], OK),
        (FLASH_DEVICE_ID, [2, 0, 0x6_3E01, 0], BAD),
        (FLASH_DEVICE_ID, [2, 0x6_3DFF, 1, 0], OK),
        (FLASH_DEVICE_ID, [2, 0x6_3E00, 0, 0], OK),
        (FLASH_DEVICE_ID, [2, 0x6_3E00, 1, 0], BAD),
        (FLASH_DEVICE_ID, [2, u64::MAX, 1, 0], BAD),
        // The access check and the region's check come before the range and
        // the flags.
        (FLASH_DEVICE_ID, [0, u64::MAX, 1, 1], DENIED),
        (FLASH_DEVICE_ID, [7, u64::MAX, 1, 1], NO_REGION),
    ];
    for &(id, [region, start, count, flags], expected) in rows {
        let (device, access) = device(id);
        assert_eq!(
            device_read_check(device, access, region, start, count, flags),
            expected,
            "device {id}: {region:#x} {start:#x} {count:#x} {flags:#x}"
        );
    }

    let (flash, access) = device(FLASH_DEVICE_ID);
    // lv1 refuses each flag bit but 1, 2, 5 and 24 to 32. Bit 32 changes the
    // count of the regions, which this check does not cover.
    for bit in (0..64).filter(|&bit| bit != 32) {
        let expected = match bit {
            1 | 2 | 5 | 24..=31 => OK,
            _ => BAD,
        };
        let answer = device_read_check(flash, access, 2, 0, 1, 1 << bit);
        assert_eq!(answer, expected, "flag bit {bit}");
    }

    // Access lists that no capture holds. lv1 counts a region whose first
    // rights are all ones, the read right is bit 0, and the entry of the
    // partition need not come first.
    const fn entry(laid: u64, rights: u64) -> Option<AccessEntry> {
        Some(AccessEntry { laid, rights })
    }
    const fn list(first: Option<AccessEntry>, second: Option<AccessEntry>) -> AccessList {
        let mut list = [None; ACCESS_ENTRIES];
        list[0] = first;
        list[1] = second;
        list
    }
    const MADE: DeviceAccess = DeviceAccess {
        id: FLASH_DEVICE_ID,
        regions: &[
            list(entry(GAME_OS, u64::MAX), None),
            list(entry(GAME_OS, 2), None),
            list(entry(0, 3), entry(GAME_OS, 3)),
        ],
    };
    let answers = [0, 1, 2].map(|region| device_read_check(flash, &MADE, region, 0, 0, 0));
    assert_eq!(answers, [OK, DENIED, OK]);
}

#[test]
fn each_counted_region_is_its_captured_region_and_ends_inside_its_device() {
    // `storage_region_console_tests` checks these lists against the console
    // capture of each region object.
    let managers = region_managers("4.93").expect("the 4.93 managers");
    let mut regions = 0;
    let mut hidden = Vec::new();
    for id in [DISK_DEVICE_ID, FLASH_DEVICE_ID] {
        let (device, access) = device(id);
        let Some(RegionCreation::Manager(manager)) =
            managers.device(id).map(|device| device.creation)
        else {
            panic!("device {id} has no manager");
        };
        let places: Vec<usize> = (0..8)
            .filter_map(|region| counted_region(access, region))
            .filter_map(|list| access.regions.iter().position(|at| std::ptr::eq(at, list)))
            .collect();
        let captured: Vec<(u64, u64)> = places
            .iter()
            .map(|&place| manager.regions[place])
            .map(|region| (region.start, region.size))
            .collect();
        let checked: Vec<(u64, u64)> = device
            .regions
            .iter()
            .map(|region| (region.start, region.size))
            .collect();
        assert_eq!(checked, captured, "device {id}");
        for region in device.regions {
            assert!(region.start + region.size <= device.n_blocks, "{region:?}");
            regions += 1;
        }
        let uncounted = (0..manager.regions.len()).filter(|place| !places.contains(place));
        hidden.extend(uncounted.map(|place| manager.regions[place].size));
    }
    assert_eq!(regions, 10);
    // The disk hides the region that holds the sectors of the flash device,
    // so a read inside the flash device is inside that region.
    assert_eq!(hidden, [device(FLASH_DEVICE_ID).0.n_blocks]);
}
