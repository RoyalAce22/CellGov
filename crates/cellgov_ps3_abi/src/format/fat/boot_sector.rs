//! The boot sector of a FAT12 or FAT16 volume.
//!
//! Facts: `topic:lv2.fat.format`, `topic:lv2.fat.mount`.

use super::table::FatType;

/// The bytes of one sector.
pub const SECTOR_BYTES: usize = 512;

/// The sectors before the first FAT.
pub const RESERVED_SECTORS: u16 = 1;

/// The number of FATs.
pub const FAT_COUNT: u8 = 2;

/// The entries of the root directory.
pub const ROOT_ENTRIES: u16 = 512;

/// The jump instruction at byte 0.
pub(super) const JUMP: [u8; 3] = [0xE9, 0x00, 0x00];

/// The media byte at byte 21.
pub(super) const MEDIA: u8 = 0xF8;

/// The value that announces the label and the type text. It is at byte 38, or
/// at byte 66 on a FAT32 volume.
pub(super) const EXTENDED_SIGNATURE: u8 = 0x29;

/// The two bytes that end a boot sector.
pub(super) const SIGNATURE: [u8; 2] = [0x55, 0xAA];

/// The fields of a boot sector that depend on the size of the volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootSector {
    /// The type that the text at byte 54 names.
    pub fat_type: FatType,
    /// The sectors of one cluster.
    pub sectors_per_cluster: u8,
    /// The sectors of one FAT.
    pub sectors_per_fat: u16,
    /// The sectors of the volume. A number of at most 0xFFFF goes to the
    /// 16-bit field at byte 19. A larger number goes to the 32-bit field at
    /// byte 32. The other field is 0.
    pub total_sectors: u32,
}

impl BootSector {
    /// The 512 bytes of the sector.
    pub fn to_bytes(self) -> [u8; SECTOR_BYTES] {
        let (short_total, long_total) = match u16::try_from(self.total_sectors) {
            Ok(total) => (total, 0),
            Err(_) => (0, self.total_sectors),
        };
        let mut sector = [0; SECTOR_BYTES];
        let mut put = |at: usize, bytes: &[u8]| sector[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &JUMP);
        put(3, b"        ");
        put(11, &(SECTOR_BYTES as u16).to_le_bytes());
        put(13, &[self.sectors_per_cluster]);
        put(14, &RESERVED_SECTORS.to_le_bytes());
        put(16, &[FAT_COUNT]);
        put(17, &ROOT_ENTRIES.to_le_bytes());
        put(19, &short_total.to_le_bytes());
        put(21, &[MEDIA]);
        put(22, &self.sectors_per_fat.to_le_bytes());
        put(32, &long_total.to_le_bytes());
        put(38, &[EXTENDED_SIGNATURE]);
        put(43, b"NO NAME    ");
        put(54, self.fat_type.text());
        put(510, &SIGNATURE);
        sector
    }
}

#[cfg(test)]
#[path = "tests/boot_sector_tests.rs"]
mod tests;
