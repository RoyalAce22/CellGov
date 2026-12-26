//! Host trees for the tests of the volume.

use std::path::Path;

use cellgov_lv1::SectorSource;
use cellgov_testkit::fat::FatReader;
use cellgov_testkit::scratch::{scratch_labeled, ScratchDir};

use super::FlashVolume;

/// The sectors of region 2 of the flash device.
pub const REGION: u64 = 409_088;

/// The sectors of region 4 of the flash device.
pub const REGION_4: u64 = 0x400;

/// Puts the file `path` with `bytes` below `root`, or a directory with no
/// names when `path` ends with `/`.
pub fn put(root: &Path, path: &str, bytes: &[u8]) {
    let host = root.join(path);
    if path.ends_with('/') {
        std::fs::create_dir_all(host).unwrap();
        return;
    }
    std::fs::create_dir_all(host.parent().unwrap()).unwrap();
    std::fs::write(host, bytes).unwrap();
}

/// A host tree of `files`, which the host makes in their order.
pub fn tree<'a>(files: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> ScratchDir {
    let root = scratch_labeled("flash_volume");
    for (path, bytes) in files {
        put(&root, path, bytes);
    }
    root
}

/// `len` bytes that differ from cluster to cluster.
pub fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i / 251 + i) as u8).collect()
}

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
