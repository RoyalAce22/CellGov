//! Reads of the volume for its tests.

use cellgov_lv1::SectorSource;
use cellgov_testkit::fat::FatReader;

use super::FlashVolume;

pub use crate::kernel::host_tree_support::{pattern, put, tree};

/// The sectors of region 2 of the flash device.
pub const REGION: u64 = 409_088;

/// The sectors of region 4 of the flash device.
pub const REGION_4: u64 = 0x400;

/// `count` sectors of `volume` from the sector `start`.
pub fn sectors(volume: &FlashVolume, start: u64, count: usize) -> Vec<u8> {
    let mut bytes = vec![0xEE; count * 512];
    volume.read(start, &mut bytes).unwrap();
    bytes
}

/// `volume` of a region of `region_sectors` sectors, mounted by a reader that
/// is independent of the generator.
pub fn mount(volume: &FlashVolume, region_sectors: u64) -> FatReader<'_> {
    FatReader::mount(region_sectors, |start, bytes| {
        volume.read(start, bytes).unwrap();
    })
}
