use super::*;
use crate::lv1::storage_device_read::DISK_DEVICE_ID;
use crate::lv1::storage_registration::registration;

#[test]
fn each_region_has_the_size_that_the_console_registered() {
    let disk = registration("4.93").unwrap().device(DISK_DEVICE_ID);
    let regions = disk.unwrap().regions;
    for (region, sectors) in [
        (DEV_HDD0_REGION, DEV_HDD0_REGION_SECTORS),
        (DEV_HDD1_REGION, DEV_HDD1_REGION_SECTORS),
    ] {
        assert_eq!(regions[region as usize].size, sectors, "region {region}");
    }
}
