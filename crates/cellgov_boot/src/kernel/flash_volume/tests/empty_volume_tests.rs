//! The empty `/dev_flash2` volume.

use cellgov_lv1::{SectorSource, SectorSourceError};
use cellgov_testkit::fat16::Fat16Reader;

use super::support::sectors;
use super::FlashVolume;

/// The sectors of region 3 of the flash device.
const REGION: u64 = 0x8000;

#[test]
fn an_independent_reader_mounts_the_dev_flash2_volume_and_finds_no_file() {
    let volume = FlashVolume::empty_dev_flash2();
    let reader = Fat16Reader::mount(REGION, |start, bytes| volume.read(start, bytes).unwrap());
    assert_eq!(reader.entries(), []);
}

#[test]
fn the_dev_flash2_volume_has_only_the_start_of_each_fat_after_its_boot_sector() {
    let volume = FlashVolume::empty_dev_flash2();
    let after_boot = sectors(&volume, 1, REGION as usize - 1);
    let mut expected = vec![0; after_boot.len()];
    for fat in [0, 127] {
        expected[fat * 512..][..4].copy_from_slice(&[0xF8, 0xFF, 0xFF, 0xFF]);
    }
    assert!(after_boot == expected);
    let past = Err(SectorSourceError::PastEnd { sector: REGION });
    assert_eq!(volume.read(REGION - 1, &mut [0; 1024]), past);
}
