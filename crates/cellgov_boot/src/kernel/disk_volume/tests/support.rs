//! Volumes and reads of them for the tests of the volume.

use cellgov_lv1::SectorSource;
use cellgov_testkit::ufs::UfsReader;

use super::geometry::Geometry;
use super::DiskVolume;

pub use crate::kernel::host_tree_support::{directory, file, pattern, put, tree};

/// A volume of 5 cylinder groups of 1 MiB. The last one has 62 fragments,
/// so its last block is not whole. The region has 5 more sectors.
///
/// Each group has 128 inodes, and its data starts at the fragment 36. The
/// summaries take the fragment 36 of the first group.
pub const SMALL: Geometry = Geometry {
    region_sectors: 8 * (4 * 256 + 62) + 5,
    fragments: 4 * 256 + 62,
    groups: 5,
    group_fragments: 256,
    group_inodes: 128,
};

/// `count` fragments of `volume` from the fragment `first`.
pub fn fragments(volume: &DiskVolume, first: u64, count: usize) -> Vec<u8> {
    let mut bytes = vec![0xEE; count * 4096];
    volume.read(8 * first, &mut bytes).unwrap();
    bytes
}

/// `volume` of a region of `region_sectors` sectors, mounted by a reader that
/// is independent of the generator.
pub fn mount(volume: &DiskVolume, region_sectors: u64) -> UfsReader<'_> {
    UfsReader::mount(region_sectors, |start, bytes| {
        volume.read(start, bytes).unwrap();
    })
}
