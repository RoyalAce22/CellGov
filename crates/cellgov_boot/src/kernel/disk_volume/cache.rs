//! The empty FAT32 volume of `/dev_hdd1`, region 2 of the disk.
//!
//! The shell does not format this region. If no mount of it succeeds, the
//! shell goes on without the volume.
//!
//! No capture holds the sectors of a console's region. CellGov declares an
//! empty volume, with the bytes that the LV2 kernel's formatter writes for a
//! region of this size. This is a choice about the emulated disk, and no
//! claim about the content of a console's disk.
//!
//! Facts: `topic:vsh.hdd1`, `topic:lv2.fat.format`.

use std::fmt;

use cellgov_install::manifest::sha256_of;
use cellgov_lv1::{SectorSource, SectorSourceError};
use cellgov_ps3_abi::format::fat::{
    fat32_info_sector, Fat32BootSector, FAT16_MAX_CLUSTERS, FAT32_BOOT_COPY_SECTOR,
    FAT32_CLUSTER_SECTORS, FAT32_ENTRY_BYTES, FAT32_FIRST_BYTES, FAT32_INFO_SECTOR,
    FAT32_RESERVED_SECTORS, FAT_COUNT, FIRST_CLUSTER, RESERVED_SECTORS, SECTOR_BYTES,
};
use cellgov_ps3_abi::lv1::disk_region::DEV_HDD1_REGION_SECTORS;

/// The most sectors after the first reserved sector and a root directory of
/// 512 entries for which the formatter makes no FAT32 volume.
///
/// Facts: `lv2.fat.format.fat32_limit`.
const FAT16_MAX_LEFT: u64 =
    FAT16_MAX_CLUSTERS as u64 * FAT32_CLUSTER_SECTORS + FAT_COUNT as u64 * 256;

/// The boot sector of the `/dev_hdd1` volume.
const BOOT_SECTOR: Fat32BootSector = boot_sector(DEV_HDD1_REGION_SECTORS);

/// The boot sector that the formatter makes for a region of `region_sectors`
/// sectors.
///
/// Facts: `lv2.fat.format.fat32_clusters`, `lv2.fat.format.fat32_fat_sectors`,
/// `lv2.fat.format.fat32_total_sectors`.
const fn boot_sector(region_sectors: u64) -> Fat32BootSector {
    let root_sectors = 32;
    let left = region_sectors - RESERVED_SECTORS as u64 - root_sectors;
    assert!(left > FAT16_MAX_LEFT, "the formatter makes no FAT32 volume");
    let left = region_sectors - FAT32_RESERVED_SECTORS as u64;
    let sector_bytes = SECTOR_BYTES as u64;
    let estimate = (left / FAT32_CLUSTER_SECTORS + FIRST_CLUSTER as u64) * FAT32_ENTRY_BYTES;
    let estimate = estimate.div_ceil(sector_bytes);
    let clusters = (left - FAT_COUNT as u64 * estimate) / FAT32_CLUSTER_SECTORS;
    // The formatter sizes a FAT from the clusters alone. The assertion checks
    // that the FAT also holds the entries of the clusters 0 and 1.
    let fat_sectors = (clusters * FAT32_ENTRY_BYTES).div_ceil(sector_bytes);
    let entries = clusters + FIRST_CLUSTER as u64;
    assert!(entries * FAT32_ENTRY_BYTES <= fat_sectors * sector_bytes);
    let total = FAT32_RESERVED_SECTORS as u64
        + FAT_COUNT as u64 * fat_sectors
        + clusters * FAT32_CLUSTER_SECTORS;
    assert!(total <= region_sectors && total <= u32::MAX as u64);
    Fat32BootSector {
        sectors_per_cluster: FAT32_CLUSTER_SECTORS as u8,
        sectors_per_fat: fat_sectors as u32,
        total_sectors: total as u32,
    }
}

/// The volume of the region of the disk that holds `/dev_hdd1`, with no file.
pub struct CacheVolume {
    /// Each sector that does not hold only zeros, in rising order.
    sectors: [(u64, [u8; SECTOR_BYTES]); 5],
    identity: [u8; 32],
}

impl fmt::Debug for CacheVolume {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CacheVolume")
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

impl CacheVolume {
    /// The empty volume.
    ///
    /// The formatter puts the first entries in the first FAT only, so the
    /// second FAT holds only zeros.
    ///
    /// Facts: `lv2.fat.format.fat32_info_places`, `lv2.fat.format.fat32_fats`,
    /// `lv2.fat.format.fat32_root`.
    pub fn empty() -> Self {
        let boot = BOOT_SECTOR.to_bytes();
        let info = fat32_info_sector();
        let mut fat = [0; SECTOR_BYTES];
        fat[..FAT32_FIRST_BYTES.len()].copy_from_slice(&FAT32_FIRST_BYTES);
        let sectors = [
            (0, boot),
            (u64::from(FAT32_INFO_SECTOR), info),
            (u64::from(FAT32_BOOT_COPY_SECTOR), boot),
            (u64::from(FAT32_BOOT_COPY_SECTOR + FAT32_INFO_SECTOR), info),
            (u64::from(FAT32_RESERVED_SECTORS), fat),
        ];
        let mut identified = DEV_HDD1_REGION_SECTORS.to_le_bytes().to_vec();
        for (sector, bytes) in &sectors {
            identified.extend_from_slice(&sector.to_le_bytes());
            identified.extend_from_slice(bytes);
        }
        Self {
            sectors,
            identity: sha256_of(&identified),
        }
    }
}

impl SectorSource for CacheVolume {
    fn identity(&self) -> [u8; 32] {
        self.identity
    }

    fn read(&self, start: u64, sectors: &mut [u8]) -> Result<(), SectorSourceError> {
        let count = (sectors.len() / SECTOR_BYTES) as u64;
        let end = start.checked_add(count);
        if end.is_none_or(|end| end > DEV_HDD1_REGION_SECTORS) {
            return Err(SectorSourceError::PastEnd {
                sector: start.max(DEV_HDD1_REGION_SECTORS),
            });
        }
        sectors.fill(0);
        for (sector, bytes) in &self.sectors {
            let Some(skipped) = sector.checked_sub(start) else {
                continue;
            };
            if skipped < count {
                let at = skipped as usize * SECTOR_BYTES;
                sectors[at..at + SECTOR_BYTES].copy_from_slice(bytes);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "tests/cache_tests.rs"]
mod tests;
