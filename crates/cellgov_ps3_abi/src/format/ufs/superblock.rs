//! The superblock of a UFS2 volume.

use super::cylinder_group::{Summary, CLUSTER_SUMMARIES};
use super::inode::{DIRECT_BLOCKS, INDIRECT_LEVELS, INODES_PER_BLOCK, POINTERS_PER_BLOCK};
use super::put;

/// The bytes of one fragment, the smallest part of the volume that a file
/// can take.
///
/// Facts: `lv2.ufs.format.sizes`.
pub const FRAGMENT_BYTES: usize = 4096;

/// The bytes of one block.
///
/// Facts: `lv2.ufs.format.sizes`.
pub const BLOCK_BYTES: usize = 16384;

/// The fragments of one block.
pub const BLOCK_FRAGMENTS: u64 = (BLOCK_BYTES / FRAGMENT_BYTES) as u64;

/// The bytes of the volume for each inode.
///
/// Facts: `lv2.ufs.format.tuning`.
pub const BYTES_PER_INODE: u64 = 8192;

/// The byte of the volume where the superblock starts: the first place that
/// the LV2 kernel's mount and the shell's checker read.
///
/// Facts: `lv2.ufs.mount.superblock_places`.
pub const SUPERBLOCK_PLACE: u64 = 65536;

/// The bytes that the volume keeps for a superblock.
pub const SUPERBLOCK_AREA_BYTES: usize = 8192;

/// The bytes of a superblock that hold fields, in whole fragments.
const SUPERBLOCK_BYTES: u32 = FRAGMENT_BYTES as u32;

/// The fragment at [`SUPERBLOCK_PLACE`].
pub const SUPERBLOCK_FRAGMENT: u64 = SUPERBLOCK_PLACE / FRAGMENT_BYTES as u64;

/// The fragment of each cylinder group that starts its copy of the
/// superblock: the first block after the superblock's own area.
///
/// It is the byte 0x14000 in the first group, where the LV2 kernel's mount
/// reads the fragment size before it reads the superblock.
///
/// Facts: `lv2.ufs.mount.probe_read`.
pub const BACKUP_FRAGMENT: u64 = (SUPERBLOCK_PLACE + SUPERBLOCK_AREA_BYTES as u64)
    .div_ceil(BLOCK_BYTES as u64)
    * BLOCK_FRAGMENTS;

/// The fragment of each cylinder group that starts its own map.
pub const GROUP_FRAGMENT: u64 = BACKUP_FRAGMENT + BLOCK_FRAGMENTS;

/// The fragment of each cylinder group that starts its inodes.
pub const INODE_FRAGMENT: u64 = GROUP_FRAGMENT + BLOCK_FRAGMENTS;

const _: () = assert!(BACKUP_FRAGMENT * FRAGMENT_BYTES as u64 == 0x14000);

/// The sector size to which a fragment address converts.
const SECTOR_BYTES: usize = 512;

/// `fs_magic` of a UFS2 volume.
///
/// Facts: `lv2.ufs.mount.magic`.
const MAGIC: u32 = 0x1954_0119;

/// `fs_minfree`, `fs_maxcontig`, `fs_maxbpg`, `fs_avgfilesize` and
/// `fs_avgfpdir`.
///
/// Facts: `lv2.ufs.format.tuning`.
const FREE_PERCENT: u32 = 8;
const MAX_CONTIGUOUS: u32 = 8;
const MAX_BLOCKS_PER_GROUP: u32 = (BLOCK_BYTES / 8) as u32;
const AVERAGE_FILE_BYTES: u32 = 16384;
const AVERAGE_DIRECTORY_FILES: u32 = 64;

/// `fs_clean` of a volume that no one mounted for writes since its last
/// clean end.
///
/// Facts: `lv2.ufs.mount.unclean`, `lv2.ufs.shell_check.clean_byte`.
const CLEAN: u8 = 1;

/// The bit of `fs_old_flags` that says that `fs_flags` holds the flags.
///
/// Facts: `lv2.ufs.format.old_flags`.
const FLAGS_MOVED: u8 = 0x80;

/// The bit of `fs_flags` that selects soft updates.
///
/// Facts: `lv2.ufs.shell_check.soft_updates`, `lv2.ufs.format.soft_updates`.
const SOFT_UPDATES: u32 = 0x2;

/// The longest text of a symbolic link that an inode holds itself.
const SHORT_LINK_BYTES: u32 = ((DIRECT_BLOCKS + INDIRECT_LEVELS) * 8) as u32;

/// The fields of a superblock that depend on the size and the content of the
/// volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Superblock {
    /// The fragments of the volume.
    pub fragments: u64,
    /// The fragments of the volume that can hold files and directories.
    pub data_fragments: u64,
    /// The cylinder groups.
    pub groups: u32,
    /// The fragments of one cylinder group. The last group can have fewer.
    pub group_fragments: u32,
    /// The inodes of one cylinder group, a multiple of [`INODES_PER_BLOCK`].
    pub group_inodes: u32,
    /// The bytes of a cylinder group's map, in whole fragments.
    pub group_bytes: u32,
    /// The fragment that starts the summaries of the cylinder groups.
    pub summary_fragment: u64,
    /// The bytes of those summaries, in whole fragments.
    pub summary_bytes: u32,
    /// The sum of the summaries.
    pub total: Summary,
}

impl Superblock {
    /// The [`SUPERBLOCK_AREA_BYTES`] bytes of the superblock.
    ///
    /// The time stamps and the id of the volume are 0. The volume is clean,
    /// and selects soft updates.
    pub fn to_bytes(self) -> Vec<u8> {
        let mut bytes = vec![0; SUPERBLOCK_AREA_BYTES];
        let mut word = |at: usize, value: u32| put(&mut bytes, at, &value.to_be_bytes());
        word(8, BACKUP_FRAGMENT as u32);
        word(12, GROUP_FRAGMENT as u32);
        word(16, INODE_FRAGMENT as u32);
        let inode_blocks = u64::from(self.group_inodes) / INODES_PER_BLOCK as u64;
        word(20, (INODE_FRAGMENT + inode_blocks * BLOCK_FRAGMENTS) as u32);
        word(44, self.groups);
        word(48, BLOCK_BYTES as u32);
        word(52, FRAGMENT_BYTES as u32);
        word(56, BLOCK_FRAGMENTS as u32);
        word(60, FREE_PERCENT);
        word(72, !(BLOCK_BYTES as u32 - 1));
        word(76, !(FRAGMENT_BYTES as u32 - 1));
        word(80, BLOCK_BYTES.ilog2());
        word(84, FRAGMENT_BYTES.ilog2());
        word(88, MAX_CONTIGUOUS);
        word(92, MAX_BLOCKS_PER_GROUP);
        word(96, BLOCK_FRAGMENTS.ilog2());
        word(100, (FRAGMENT_BYTES / SECTOR_BYTES).ilog2());
        word(104, SUPERBLOCK_BYTES);
        word(116, POINTERS_PER_BLOCK as u32);
        word(120, INODES_PER_BLOCK as u32);
        word(156, self.summary_bytes);
        word(160, self.group_bytes);
        word(184, self.group_inodes);
        word(188, self.group_fragments);
        word(860, BLOCK_BYTES as u32);
        word(1196, AVERAGE_FILE_BYTES);
        word(1200, AVERAGE_DIRECTORY_FILES);
        word(1312, SOFT_UPDATES);
        word(1316, CLUSTER_SUMMARIES as u32);
        word(1320, SHORT_LINK_BYTES);
        word(1372, MAGIC);
        let mut long = |at: usize, value: u64| put(&mut bytes, at, &value.to_be_bytes());
        long(1000, SUPERBLOCK_PLACE);
        long(1008, u64::from(self.total.directories));
        long(1016, u64::from(self.total.free_blocks));
        long(1024, u64::from(self.total.free_inodes));
        long(1032, u64::from(self.total.free_fragments));
        long(1080, self.fragments);
        long(1088, self.data_fragments);
        long(1096, self.summary_fragment);
        long(1328, max_file_bytes());
        long(1336, BLOCK_BYTES as u64 - 1);
        long(1344, FRAGMENT_BYTES as u64 - 1);
        put(&mut bytes, 209, &[CLEAN]);
        put(&mut bytes, 211, &[FLAGS_MOVED]);
        bytes
    }
}

/// `fs_maxfilesize`: the bytes that the pointers of one inode can reach, less
/// 1.
fn max_file_bytes() -> u64 {
    let pointers = POINTERS_PER_BLOCK as u64;
    let indirect: u64 = (1..=INDIRECT_LEVELS as u32)
        .map(|level| pointers.pow(level))
        .sum();
    (DIRECT_BLOCKS as u64 + indirect) * BLOCK_BYTES as u64 - 1
}

#[cfg(test)]
#[path = "tests/superblock_tests.rs"]
mod tests;
