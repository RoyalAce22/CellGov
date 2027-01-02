use super::*;
use crate::lv1::storage_device_read::FLASH_DEVICE_ID;
use crate::lv1::storage_registration::registration;

#[test]
fn each_region_has_the_size_that_the_console_registered() {
    let flash = registration("4.93").unwrap().device(FLASH_DEVICE_ID);
    let regions = flash.unwrap().regions;
    let rows = [
        (DEV_FLASH2_REGION, DEV_FLASH2_REGION_SECTORS),
        (DEV_FLASH3_REGION, DEV_FLASH3_REGION_SECTORS),
    ];
    for (region, sectors) in rows {
        assert_eq!(regions[region as usize].size, sectors, "region {region}");
    }
}
