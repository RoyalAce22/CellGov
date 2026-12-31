//! The sectors that the LV2 kernel's formatter writes with content on a FAT32
//! volume.
//!
//! Facts: `topic:lv2.fat.format`.

use super::boot_sector::{EXTENDED_SIGNATURE, FAT_COUNT, JUMP, MEDIA, SECTOR_BYTES, SIGNATURE};

/// The sectors before the first FAT of a FAT32 volume.
pub const FAT32_RESERVED_SECTORS: u16 = 32;

/// The sectors of one cluster of a FAT32 volume: 32,768 bytes.
///
/// Facts: `lv2.fat.format.fat32_clusters`.
pub const FAT32_CLUSTER_SECTORS: u64 = 64;

/// The bytes of one entry of the FAT of a FAT32 volume.
///
/// Facts: `lv2.fat.format.fat32_clusters`.
pub const FAT32_ENTRY_BYTES: u64 = 4;

/// The sector of the first information sector.
pub const FAT32_INFO_SECTOR: u16 = 1;

/// The sector of the copy of the boot sector. A copy of the information
/// sector follows it.
pub const FAT32_BOOT_COPY_SECTOR: u16 = 6;

/// The first cluster of the root directory.
const ROOT_CLUSTER: u32 = 2;

/// The bytes that start the first FAT: the entries of the clusters 0 and 1,
/// and the entry of the only cluster of the root directory.
pub const FAT32_FIRST_BYTES: [u8; 12] = [
    0xF8, 0xFF, 0xFF, 0x0F, 0xFF, 0xFF, 0xFF, 0x0F, 0xFF, 0xFF, 0xFF, 0x0F,
];

/// The fields of a FAT32 boot sector that depend on the size of the volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fat32BootSector {
    /// The sectors of one cluster.
    pub sectors_per_cluster: u8,
    /// The sectors of one FAT.
    pub sectors_per_fat: u32,
    /// The sectors of the volume.
    pub total_sectors: u32,
}

impl Fat32BootSector {
    /// The 512 bytes of the sector.
    pub fn to_bytes(self) -> [u8; SECTOR_BYTES] {
        let mut sector = [0; SECTOR_BYTES];
        let mut put = |at: usize, bytes: &[u8]| sector[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &JUMP);
        put(3, b"        ");
        put(11, &(SECTOR_BYTES as u16).to_le_bytes());
        put(13, &[self.sectors_per_cluster]);
        put(14, &FAT32_RESERVED_SECTORS.to_le_bytes());
        put(16, &[FAT_COUNT]);
        put(21, &[MEDIA]);
        put(32, &self.total_sectors.to_le_bytes());
        put(36, &self.sectors_per_fat.to_le_bytes());
        put(44, &ROOT_CLUSTER.to_le_bytes());
        put(48, &FAT32_INFO_SECTOR.to_le_bytes());
        put(50, &FAT32_BOOT_COPY_SECTOR.to_le_bytes());
        put(66, &[EXTENDED_SIGNATURE]);
        put(71, b"NO NAME    ");
        put(82, b"FAT32   ");
        put(510, &SIGNATURE);
        sector
    }
}

/// The 512 bytes of the information sector. The number of free clusters and
/// the next free cluster are not known.
pub fn fat32_info_sector() -> [u8; SECTOR_BYTES] {
    let mut sector = [0; SECTOR_BYTES];
    sector[..4].copy_from_slice(b"RRaA");
    sector[484..488].copy_from_slice(b"rrAa");
    sector[488..496].fill(0xFF);
    sector[510..].copy_from_slice(&SIGNATURE);
    sector
}

#[cfg(test)]
#[path = "tests/fat32_tests.rs"]
mod tests;
