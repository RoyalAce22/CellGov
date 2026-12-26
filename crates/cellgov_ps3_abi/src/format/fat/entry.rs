//! The 32-byte entries of a FAT directory.
//!
//! Facts: `topic:lv2.fat.entry_write`, `topic:lv2.fat.directory`.

/// The bytes of one directory entry.
pub const ENTRY_BYTES: usize = 32;

/// The attribute of a file that its owner can write.
pub const ATTRIBUTE_ARCHIVE: u8 = 0x20;

/// The attribute of a directory that its owner can write.
pub const ATTRIBUTE_DIRECTORY: u8 = 0x10;

/// The attribute bit of an entry that belongs to the system. With neither
/// bit 0x01 nor bit 0x02, its mode has the read bit of each class of user.
pub const ATTRIBUTE_SYSTEM: u8 = 0x04;

/// The number of the first cluster of a volume.
pub const FIRST_CLUSTER: u16 = 2;

/// The table entry of the last cluster of a chain on a FAT16 volume.
pub const CHAIN_END: u16 = 0xFFFF;

/// The attribute that marks a part of a long name.
const ATTRIBUTE_LONG_NAME: u8 = 0x0F;

/// The bit of the first byte that marks the last part of a long name.
const LAST_PART: u8 = 0x40;

/// The characters in one part of a long name.
const PART_CHARACTERS: usize = 13;

/// The offset in a part of the word of each character.
const CHARACTER_BYTES: [usize; PART_CHARACTERS] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];

/// The short entry of a file or a directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShortEntry {
    /// The base of 8 bytes and the extension of 3 bytes.
    pub name: [u8; 11],
    /// The attribute byte.
    pub attribute: u8,
    /// The creation, access and write date. The two times of day are 0.
    pub date: u16,
    /// The first cluster, or 0 for a file of no bytes.
    pub first_cluster: u16,
    /// The bytes of a file, or 0 for a directory.
    pub size: u32,
}

impl ShortEntry {
    /// The 32 bytes of the entry.
    pub fn to_bytes(self) -> [u8; ENTRY_BYTES] {
        let mut entry = [0; ENTRY_BYTES];
        entry[..11].copy_from_slice(&self.name);
        entry[11] = self.attribute;
        for at in [16, 18, 24] {
            entry[at..at + 2].copy_from_slice(&self.date.to_le_bytes());
        }
        entry[26..28].copy_from_slice(&self.first_cluster.to_le_bytes());
        entry[28..].copy_from_slice(&self.size.to_le_bytes());
        entry
    }
}

/// The checksum of a short name, which each part of its long name holds.
fn long_name_checksum(short: &[u8; 11]) -> u8 {
    short
        .iter()
        .fold(0u8, |sum, &c| sum.rotate_right(1).wrapping_add(c))
}

/// The number of entries that hold the long name `name`.
pub const fn long_name_entry_count(name: &str) -> usize {
    name.len().div_ceil(PART_CHARACTERS)
}

/// The entries of the long name `name` of the short name `short`, in the
/// order of the disk: the last part first.
///
/// `name` holds ASCII characters and is no longer than
/// [`LONG_NAME_LIMIT`](super::LONG_NAME_LIMIT).
pub fn long_name_entries(name: &str, short: &[u8; 11]) -> Vec<[u8; ENTRY_BYTES]> {
    let checksum = long_name_checksum(short);
    let mut entries: Vec<_> = (1u8..)
        .zip(name.as_bytes().chunks(PART_CHARACTERS))
        .map(|(number, characters)| part(number, characters, checksum))
        .collect();
    if let Some(last) = entries.last_mut() {
        last[0] |= LAST_PART;
    }
    entries.reverse();
    entries
}

/// The part `number` of a long name. One word of 0 follows the last
/// character, and words of 0xFFFF fill the rest.
fn part(number: u8, characters: &[u8], checksum: u8) -> [u8; ENTRY_BYTES] {
    let mut entry = [0; ENTRY_BYTES];
    entry[0] = number;
    entry[11] = ATTRIBUTE_LONG_NAME;
    entry[13] = checksum;
    let words = characters
        .iter()
        .map(|&c| u16::from(c))
        .chain(std::iter::once(0))
        .chain(std::iter::repeat(0xFFFF));
    for (at, word) in CHARACTER_BYTES.into_iter().zip(words) {
        entry[at..at + 2].copy_from_slice(&word.to_le_bytes());
    }
    entry
}

#[cfg(test)]
#[path = "tests/entry_tests.rs"]
mod tests;
