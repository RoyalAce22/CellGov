//! The on-disk form of a UFS2 volume. Each number is big-endian.
//!
//! The names of the parts are those of FreeBSD's `sys/ufs/ffs/fs.h`,
//! `sys/ufs/ufs/dinode.h` and `sys/ufs/ufs/dir.h`, whose layout the volume
//! has. The LV2 kernel's driver and the shell's checker read the fields at
//! the same offsets.
//!
//! Facts: `topic:lv2.ufs.mount`, `topic:lv2.ufs.shell_check`,
//! `topic:lv2.ufs.format`.

mod cylinder_group;
mod directory;
mod inode;
mod superblock;

pub use cylinder_group::{
    cylinder_group_bytes, CylinderGroup, Summary, CLUSTER_SUMMARIES, SUMMARY_BYTES,
};
pub use directory::{
    directory_bytes, DirectoryEntry, EntryKind, DIRECTORY_BLOCK_BYTES, NAME_LIMIT,
};
pub use inode::{
    Inode, DIRECT_BLOCKS, INDIRECT_LEVELS, INODES_PER_BLOCK, INODE_BYTES, MODE_DIRECTORY,
    MODE_FILE, POINTERS_PER_BLOCK, ROOT_INODE,
};
pub use superblock::{
    Superblock, BACKUP_FRAGMENT, BLOCK_BYTES, BLOCK_FRAGMENTS, BYTES_PER_INODE, FRAGMENT_BYTES,
    GROUP_FRAGMENT, INODE_FRAGMENT, SUPERBLOCK_AREA_BYTES, SUPERBLOCK_FRAGMENT, SUPERBLOCK_PLACE,
};

#[cfg(test)]
#[path = "tests/support.rs"]
mod support;

/// Puts `field` at the byte `at` of `bytes`.
fn put(bytes: &mut [u8], at: usize, field: &[u8]) {
    bytes[at..at + field.len()].copy_from_slice(field);
}
