//! The sizes of the parts of a volume, as the LV2 kernel's formatter
//! computes them from the size of the region.
//!
//! Facts: `topic:lv2.fat.format`.

use cellgov_ps3_abi::format::fat::{
    BootSector, FatType, CHAIN_END, ENTRY_BYTES, FAT12_MAX_CLUSTERS, FAT16_MAX_CLUSTERS, FAT_COUNT,
    FIRST_CLUSTER, RESERVED_SECTORS, ROOT_ENTRIES, SECTOR_BYTES,
};
use cellgov_ps3_abi::lv1::flash_region::{DEV_FLASH2_REGION_SECTORS, DEV_FLASH3_REGION_SECTORS};
use cellgov_ps3_abi::lv1::storage_device_read::DEV_FLASH_REGION_SECTORS;

/// The bytes of the root directory.
pub(super) const ROOT_BYTES: usize = ROOT_ENTRIES as usize * ENTRY_BYTES;

const ROOT_SECTORS: u64 = (ROOT_BYTES / SECTOR_BYTES) as u64;

/// The fewest sectors beside the reserved sectors and the root directory for
/// which the kernel's formatter makes a FAT16 volume: 4,085 clusters of 1
/// sector, and 2 FATs of 16 sectors.
///
/// Facts: `lv2.fat.format.fat12_limit`.
const FAT16_MIN_LEFT: u64 = 4085 + FAT_COUNT as u64 * 16;

/// The most sectors beside the reserved sectors and the root directory for
/// which the kernel's formatter makes a FAT16 volume: 65,524 clusters of 64
/// sectors, and 2 FATs of 256 sectors.
///
/// Facts: `lv2.fat.format.fat32_limit`.
const FAT16_MAX_LEFT: u64 = FAT16_MAX_CLUSTERS as u64 * 64 + FAT_COUNT as u64 * 256;

/// The sectors that the formatter takes for one FAT before it counts the
/// clusters of a FAT12 volume. The FAT can be smaller.
///
/// Facts: `lv2.fat.format.fat12_estimate`.
const FAT12_FAT_ESTIMATE: u64 = 12;

/// The geometry of the `/dev_flash` volume.
pub(super) const DEV_FLASH: Geometry = Geometry::of_region(DEV_FLASH_REGION_SECTORS);

/// The geometry of the `/dev_flash2` volume.
pub(super) const DEV_FLASH2: Geometry = Geometry::of_region(DEV_FLASH2_REGION_SECTORS);

/// The geometry of the `/dev_flash3` volume.
pub(super) const DEV_FLASH3: Geometry = Geometry::of_region(DEV_FLASH3_REGION_SECTORS);

/// The sizes of a volume that starts at the first sector of its region, with
/// the FATs aligned to 1 sector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Geometry {
    /// The type of the volume.
    pub fat_type: FatType,
    /// The sectors of the region.
    pub region_sectors: u64,
    /// The sectors of one cluster.
    pub sectors_per_cluster: u8,
    /// The sectors of one FAT.
    pub fat_sectors: u16,
    /// The clusters of the volume.
    pub clusters: u32,
}

impl Geometry {
    /// The geometry for a region of `region_sectors` sectors.
    ///
    /// # Panics
    ///
    /// Panics if the region has no FAT12 or FAT16 volume. Each caller is a
    /// constant, so such a region does not build.
    const fn of_region(region_sectors: u64) -> Self {
        let left = region_sectors - RESERVED_SECTORS as u64 - ROOT_SECTORS;
        assert!(left <= FAT16_MAX_LEFT, "the formatter makes a FAT32 volume");
        let (fat_type, per_cluster, clusters) = if left < FAT16_MIN_LEFT {
            fat12_clusters(left)
        } else {
            fat16_clusters(left)
        };
        assert!(per_cluster <= 128, "the driver takes no larger cluster");
        assert!(clusters + FIRST_CLUSTER as u64 <= CHAIN_END as u64);
        // The formatter's size of a FAT counts no entry for the clusters 0
        // and 1, so the size must still hold `entries`.
        let entries = clusters + FIRST_CLUSTER as u64;
        let (fat_bytes, needed) = match fat_type {
            FatType::Fat12 => (clusters + clusters / 2, (3 * entries).div_ceil(2)),
            FatType::Fat16 => (2 * clusters, 2 * entries),
        };
        let fat_sectors = fat_bytes.div_ceil(SECTOR_BYTES as u64);
        assert!(needed <= fat_sectors * SECTOR_BYTES as u64);
        let geometry = Self {
            fat_type,
            region_sectors,
            sectors_per_cluster: per_cluster as u8,
            fat_sectors: fat_sectors as u16,
            clusters: clusters as u32,
        };
        assert!(geometry.total_sectors() <= region_sectors);
        assert!(region_sectors <= u32::MAX as u64);
        geometry
    }

    /// The first sector of the first cluster.
    pub const fn cluster_start(self) -> u64 {
        RESERVED_SECTORS as u64 + FAT_COUNT as u64 * self.fat_sectors as u64 + ROOT_SECTORS
    }

    /// The sectors of the volume. The region can have more.
    pub const fn total_sectors(self) -> u64 {
        self.cluster_start() + self.sectors_per_cluster as u64 * self.clusters as u64
    }

    /// The bytes of one cluster.
    pub const fn cluster_bytes(self) -> usize {
        self.sectors_per_cluster as usize * SECTOR_BYTES
    }

    /// The bytes of one FAT.
    pub const fn fat_bytes(self) -> usize {
        self.fat_sectors as usize * SECTOR_BYTES
    }

    /// The boot sector of the volume.
    pub fn boot_sector(self) -> BootSector {
        BootSector {
            fat_type: self.fat_type,
            sectors_per_cluster: self.sectors_per_cluster,
            sectors_per_fat: self.fat_sectors,
            total_sectors: self.total_sectors() as u32,
        }
    }
}

/// The type, the sectors per cluster and the clusters of a FAT12 volume with
/// `left` sectors beside the reserved sectors and the root directory.
///
/// Facts: `lv2.fat.format.fat12_clusters`.
const fn fat12_clusters(left: u64) -> (FatType, u64, u64) {
    let mut per_cluster = 1;
    let mut clusters = left - FAT_COUNT as u64 * FAT12_FAT_ESTIMATE;
    while clusters > FAT12_MAX_CLUSTERS as u64 {
        per_cluster *= 2;
        clusters /= 2;
    }
    (FatType::Fat12, per_cluster, clusters)
}

/// The values of [`fat12_clusters`] for a FAT16 volume.
const fn fat16_clusters(left: u64) -> (FatType, u64, u64) {
    // The first power of two that gives few enough clusters.
    let mut per_cluster = 1;
    let mut clusters = clusters_of(left, per_cluster);
    while clusters > FAT16_MAX_CLUSTERS as u64 {
        per_cluster *= 2;
        clusters = clusters_of(left, per_cluster);
    }
    assert!(
        clusters > FAT12_MAX_CLUSTERS as u64,
        "the driver takes a FAT12 volume"
    );
    (FatType::Fat16, per_cluster, clusters)
}

/// The clusters of `per_cluster` sectors that `left` sectors hold beside the
/// FATs of a FAT16 volume.
///
/// Facts: `lv2.fat.format.fat_estimate`.
const fn clusters_of(left: u64, per_cluster: u64) -> u64 {
    let entries = SECTOR_BYTES as u64 / 2;
    let fats = FAT_COUNT as u64;
    let beside_one_fat = (entries - 2) * per_cluster + fats;
    let fat_sectors = (left - beside_one_fat).div_ceil(entries * per_cluster + fats) + 1;
    (left - fats * fat_sectors) / per_cluster
}
