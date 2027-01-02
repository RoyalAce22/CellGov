use super::*;
use crate::lv1::storage_device_read::{DISK_DEVICE_ID, FLASH_DEVICE_ID};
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
fn the_regions_that_the_game_os_may_write_share_no_sector() {
    // The model holds a written sector by its region, so a sector that two
    // of these regions share would have two contents.
    for (id, writable) in [(DISK_DEVICE_ID, 2), (FLASH_DEVICE_ID, 4)] {
        let (device, access) = device(id);
        let regions: Vec<_> = (0..8)
            .filter(|&region| {
                let answer = device_write_check(device, access, region, 0, 1, 0);
                answer == DeviceTransferCheck::Accepted
            })
            .filter_map(|region| region_and_access(device, access, region))
            .map(|(extent, _)| (extent.start, extent.start + extent.size))
            .collect();
        assert_eq!(regions.len(), writable, "device {id}");
        for (index, a) in regions.iter().enumerate() {
            for b in &regions[index + 1..] {
                assert!(a.1 <= b.0 || b.1 <= a.0, "device {id}: {a:x?} and {b:x?}");
            }
        }
    }
}

#[test]
fn a_write_runs_the_write_methods_checks_in_lv1s_order() {
    const NO_REGION: DeviceTransferCheck = DeviceTransferCheck::Refused(-6);
    const DENIED: DeviceTransferCheck = DeviceTransferCheck::Refused(-4);
    const BAD: DeviceTransferCheck = DeviceTransferCheck::Refused(-17);
    const OK: DeviceTransferCheck = DeviceTransferCheck::Accepted;
    // The registration capture gives region 2 of the flash device 0x63E00
    // sectors, and region 2 of the disk 0x3FFFF8 sectors.
    // Each row: the device, then the region, the start, the count, the
    // flags and the answer.
    let rows: &[(u64, [u64; 4], DeviceTransferCheck)] = &[
        (DISK_DEVICE_ID, [2, 0x3F_FFF7, 1, 0], OK),
        (DISK_DEVICE_ID, [3, 0, 1, 0], NO_REGION),
        // The first write of the 4.93 kernel to a storage device, in CellGov's run.
        (FLASH_DEVICE_ID, [2, 0xC9, 0x40, 0xC], OK),
        (FLASH_DEVICE_ID, [2, 0x6_3DFF, 1, 0], OK),
        (FLASH_DEVICE_ID, [2, 0x6_3E00, 0, 0], OK),
        (FLASH_DEVICE_ID, [2, 0x6_3E00, 1, 0], BAD),
        (FLASH_DEVICE_ID, [2, 0, 0x6_3E01, 0], BAD),
        (FLASH_DEVICE_ID, [2, u64::MAX, 1, 0], BAD),
        (FLASH_DEVICE_ID, [0, 0, 1, 0], DENIED),
        (FLASH_DEVICE_ID, [1, 0, 1, 0xC], DENIED),
        (FLASH_DEVICE_ID, [6, 0, 1, 0xC], DENIED),
        // The access check comes before the flags and the range.
        (FLASH_DEVICE_ID, [6, u64::MAX, 1, 1], DENIED),
        (FLASH_DEVICE_ID, [7, u64::MAX, 1, 1], NO_REGION),
    ];
    for &(id, [region, start, count, flags], expected) in rows {
        let (device, access) = device(id);
        assert_eq!(
            device_write_check(device, access, region, start, count, flags),
            expected,
            "device {id}: {region:#x} {start:#x} {count:#x} {flags:#x}"
        );
    }

    let (flash, access) = device(FLASH_DEVICE_ID);
    // lv1 refuses each flag bit but 1 to 5 and 24 to 34. Bits 1 and 32 change
    // the count of the regions, which this check does not cover.
    for bit in (0..64).filter(|bit| ![1, 32].contains(bit)) {
        let expected = match bit {
            2..=5 | 24..=34 => OK,
            _ => BAD,
        };
        let answer = device_write_check(flash, access, 2, 0, 1, 1 << bit);
        assert_eq!(answer, expected, "flag bit {bit}");
    }

    // Access lists that no capture holds. The right to write is bit 1.
    const fn list(rights: u64) -> AccessList {
        let mut list = [None; ACCESS_ENTRIES];
        list[0] = Some(AccessEntry {
            laid: GAME_OS,
            rights,
        });
        list
    }
    const MADE: DeviceAccess = DeviceAccess {
        id: FLASH_DEVICE_ID,
        regions: &[list(1), list(2), list(u64::MAX)],
    };
    let answers = [0, 1, 2].map(|region| device_write_check(flash, &MADE, region, 0, 0, 0));
    assert_eq!(answers, [DENIED, OK, OK]);
}
