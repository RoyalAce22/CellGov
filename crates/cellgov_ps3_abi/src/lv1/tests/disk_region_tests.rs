use super::*;
use crate::lv1::storage_device_read::DISK_DEVICE_ID;
use crate::lv1::storage_registration::registration;

#[test]
fn the_region_has_the_size_that_the_console_registered() {
    let disk = registration("4.93").unwrap().device(DISK_DEVICE_ID);
    let regions = disk.unwrap().regions;
    assert_eq!(
        regions[DEV_HDD0_REGION as usize].size,
        DEV_HDD0_REGION_SECTORS
    );
}
