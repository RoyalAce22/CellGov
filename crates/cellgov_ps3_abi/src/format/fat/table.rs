//! The file allocation table (FAT) of a volume.
//!
//! Facts: `topic:lv2.fat.entry_write`, `topic:lv2.fat.format`,
//! `topic:lv2.fat.mount`.

/// The largest number of clusters of a FAT12 volume.
pub const FAT12_MAX_CLUSTERS: u32 = 0xFF4;

/// The largest number of clusters of a FAT16 volume.
pub const FAT16_MAX_CLUSTERS: u32 = 0xFFF4;

/// The number of the first cluster of a volume.
pub const FIRST_CLUSTER: u16 = 2;

/// The link of the last cluster of a chain. A FAT12 volume keeps the low 12
/// bits.
pub const CHAIN_END: u16 = 0xFFFF;

/// The bytes that start each FAT of a FAT12 volume, in the place of the
/// entries of the clusters 0 and 1.
const FAT12_FIRST_BYTES: [u8; 3] = [0xF8, 0xFF, 0xFF];

/// The bytes that start each FAT of a FAT16 volume.
const FAT16_FIRST_BYTES: [u8; 4] = [0xF8, 0xFF, 0xFF, 0xFF];

/// The type of a volume. The LV2 kernel's driver gets it from the number of
/// clusters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FatType {
    /// Each entry of the FAT has 12 bits.
    Fat12,
    /// Each entry of the FAT has 16 bits.
    Fat16,
}

impl FatType {
    /// The text that names the type in the boot sector.
    pub(super) const fn text(self) -> &'static [u8; 8] {
        match self {
            Self::Fat12 => b"FAT12   ",
            Self::Fat16 => b"FAT16   ",
        }
    }

    /// The start of a FAT, up to the entry of the last cluster of `links`.
    ///
    /// `links` holds the entries from [`FIRST_CLUSTER`] on. Two entries of a
    /// FAT12 volume share 3 bytes: the first has the low 12 bits of the 24-bit
    /// little-endian number, and the second has the high 12 bits.
    pub fn table(self, links: &[u16]) -> Vec<u8> {
        match self {
            Self::Fat12 => {
                let mut table = FAT12_FIRST_BYTES.to_vec();
                for pair in links.chunks(2) {
                    let low = u32::from(pair[0] & 0xFFF);
                    let high = pair.get(1).map(|&link| u32::from(link & 0xFFF));
                    let bytes = (high.unwrap_or(0) << 12 | low).to_le_bytes();
                    table.extend_from_slice(match high {
                        Some(_) => &bytes[..3],
                        None => &bytes[..2],
                    });
                }
                table
            }
            Self::Fat16 => {
                let mut table = FAT16_FIRST_BYTES.to_vec();
                table.extend(links.iter().flat_map(|link| link.to_le_bytes()));
                table
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/table_tests.rs"]
mod tests;
