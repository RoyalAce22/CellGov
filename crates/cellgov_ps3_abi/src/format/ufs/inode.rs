//! An inode of a UFS2 volume.

use super::put;
use super::superblock::BLOCK_BYTES;

/// The bytes of one inode.
pub const INODE_BYTES: usize = 256;

/// The inodes of one block.
pub const INODES_PER_BLOCK: usize = BLOCK_BYTES / INODE_BYTES;

/// The block pointers of one indirect block.
pub const POINTERS_PER_BLOCK: usize = BLOCK_BYTES / 8;

/// The blocks that an inode names itself.
pub const DIRECT_BLOCKS: usize = 12;

/// The indirect pointers of an inode. The pointer n reaches its blocks
/// through n + 1 levels of indirect blocks.
pub const INDIRECT_LEVELS: usize = 3;

/// The number of the root directory's inode. The inodes 0 and 1 hold nothing.
pub const ROOT_INODE: u32 = 2;

/// The type bits of the mode of a file.
pub const MODE_FILE: u16 = 0x8000;

/// The type bits of the mode of a directory.
pub const MODE_DIRECTORY: u16 = 0x4000;

/// The generation of each inode. FreeBSD's formatter takes a random number.
/// CellGov declares this one, so that the same files give the same bytes.
const GENERATION: u32 = 1;

/// The fields of an inode that CellGov gives. The owner, the group and the
/// time stamps are 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Inode {
    /// The type bits and the access bits.
    pub mode: u16,
    /// The directory entries that name the inode.
    pub links: u16,
    /// The bytes of the content.
    pub size: u64,
    /// The sectors of 512 bytes that the content and its indirect blocks
    /// take.
    pub sectors: u64,
    /// The first fragment of each block that the inode names itself, or 0.
    pub direct: [u64; DIRECT_BLOCKS],
    /// The first fragment of each indirect block that the inode names, or 0.
    pub indirect: [u64; INDIRECT_LEVELS],
}

impl Inode {
    /// The bytes of the inode.
    pub fn to_bytes(self) -> [u8; INODE_BYTES] {
        let mut bytes = [0; INODE_BYTES];
        put(&mut bytes, 0, &self.mode.to_be_bytes());
        put(&mut bytes, 2, &self.links.to_be_bytes());
        put(&mut bytes, 16, &self.size.to_be_bytes());
        put(&mut bytes, 24, &self.sectors.to_be_bytes());
        put(&mut bytes, 80, &GENERATION.to_be_bytes());
        for (index, pointer) in self.direct.iter().chain(&self.indirect).enumerate() {
            put(&mut bytes, 112 + 8 * index, &pointer.to_be_bytes());
        }
        bytes
    }
}

#[cfg(test)]
#[path = "tests/inode_tests.rs"]
mod tests;
