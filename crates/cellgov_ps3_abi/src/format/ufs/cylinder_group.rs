//! The map of one cylinder group of a UFS2 volume: which inodes, fragments
//! and blocks are free.

use super::put;
use super::superblock::{BLOCK_BYTES, BLOCK_FRAGMENTS, FRAGMENT_BYTES};

/// `cg_magic`.
///
/// Facts: `lv2.ufs.mount.group_magic`.
const MAGIC: u32 = 0x0009_0255;

/// The offset of the first bit map, after the fields of the group.
const MAPS_START: usize = 168;

/// The bytes that the format counts for the fields of the group and the word
/// after them.
const FIELD_BYTES: usize = 176 + 4;

/// The counts of runs of free blocks that a group keeps: runs of 1 to 7
/// blocks, and runs of 8 or more.
pub const CLUSTER_SUMMARIES: usize = 8;

/// The fragments of one block, as an index.
const FRAGMENTS: usize = BLOCK_FRAGMENTS as usize;

/// The least inodes of a group that the volume says are initialized: those of
/// two blocks.
const LEAST_INITIALIZED_INODES: u32 = 2 * super::INODES_PER_BLOCK as u32;

/// The bytes of the summary of one cylinder group.
pub const SUMMARY_BYTES: usize = 16;

/// The free parts of one cylinder group, or the sum over groups.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    /// The directories.
    pub directories: u32,
    /// The blocks with no used fragment.
    pub free_blocks: u32,
    /// The free inodes.
    pub free_inodes: u32,
    /// The free fragments of the blocks that have a used fragment, or that
    /// the group does not hold in full.
    pub free_fragments: u32,
}

impl Summary {
    /// The [`SUMMARY_BYTES`] bytes of the summary.
    pub fn to_bytes(self) -> [u8; SUMMARY_BYTES] {
        let mut bytes = [0; SUMMARY_BYTES];
        put(&mut bytes, 0, &self.directories.to_be_bytes());
        put(&mut bytes, 4, &self.free_blocks.to_be_bytes());
        put(&mut bytes, 8, &self.free_inodes.to_be_bytes());
        put(&mut bytes, 12, &self.free_fragments.to_be_bytes());
        bytes
    }
}

impl std::ops::AddAssign for Summary {
    fn add_assign(&mut self, other: Self) {
        self.directories += other.directories;
        self.free_blocks += other.free_blocks;
        self.free_inodes += other.free_inodes;
        self.free_fragments += other.free_fragments;
    }
}

/// The bytes that the map of a group of `inodes` inodes and `fragments`
/// fragments needs. The map must fit in one block.
pub const fn cylinder_group_bytes(inodes: usize, fragments: usize) -> usize {
    FIELD_BYTES
        + inodes.div_ceil(8)
        + fragments.div_ceil(8)
        + CLUSTER_SUMMARIES * 4
        + (fragments / FRAGMENTS).div_ceil(8)
}

/// The map of one cylinder group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CylinderGroup {
    index: u32,
    /// The inodes of the group.
    inodes: u32,
    /// The used inodes, which are the first ones of the group.
    used_inodes: u32,
    directories: u32,
    /// The fragments of each group but the last one.
    group_fragments: u32,
    /// The fragments of this group.
    fragments: u32,
    /// One bit for each fragment of `group_fragments`, from the low bit of
    /// the first byte. A set bit is a free fragment.
    free: Vec<u8>,
}

impl CylinderGroup {
    /// The map of the group `index` with no free fragment.
    ///
    /// The group has `inodes` inodes and `fragments` fragments. The other
    /// groups have `group_fragments` fragments. The first `used_inodes`
    /// inodes are in use, and `directories` of them are directories.
    pub fn new(
        index: u32,
        inodes: u32,
        used_inodes: u32,
        directories: u32,
        group_fragments: u32,
        fragments: u32,
    ) -> Self {
        Self {
            index,
            inodes,
            used_inodes,
            directories,
            group_fragments,
            fragments,
            free: vec![0; group_fragments.div_ceil(8) as usize],
        }
    }

    /// Makes the `count` fragments from `first` free, or used.
    pub fn set_free(&mut self, first: u32, count: u32, free: bool) {
        for fragment in first..first + count {
            let bit = 1 << (fragment % 8);
            let byte = &mut self.free[fragment as usize / 8];
            if free {
                *byte |= bit;
            } else {
                *byte &= !bit;
            }
        }
    }

    /// The free fragments of the block `block`, one bit for each.
    fn block_bits(&self, block: usize) -> u8 {
        let first = block * FRAGMENTS;
        (self.free[first / 8] >> (first % 8)) & ((1 << FRAGMENTS) - 1)
    }

    /// The blocks of the group, with a last one that the group can hold in
    /// part.
    fn blocks(&self) -> usize {
        (self.fragments as usize).div_ceil(FRAGMENTS)
    }

    /// The summary of the group.
    pub fn summary(&self) -> Summary {
        let mut summary = Summary {
            directories: self.directories,
            free_inodes: self.inodes - self.used_inodes,
            ..Summary::default()
        };
        for block in 0..self.blocks() {
            match self.block_bits(block).count_ones() {
                free if free as usize == FRAGMENTS => summary.free_blocks += 1,
                free => summary.free_fragments += free,
            }
        }
        summary
    }

    /// The [`BLOCK_BYTES`] bytes of the block that starts with the map.
    ///
    /// # Panics
    ///
    /// Panics if the map does not fit in one block; see
    /// [`cylinder_group_bytes`].
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = vec![0; BLOCK_BYTES];
        let used_at = MAPS_START;
        let free_at = used_at + (self.inodes as usize).div_ceil(8);
        let maps_end = free_at + self.free.len();
        // The word before the first count is the count of runs of 0 blocks.
        let runs_at = maps_end.next_multiple_of(4) - 4;
        let clusters_at = runs_at + (CLUSTER_SUMMARIES + 1) * 4;
        let all_blocks = self.group_fragments as usize / FRAGMENTS;
        let end = clusters_at + all_blocks.div_ceil(8);

        let mut word = |at: usize, value: u32| put(&mut bytes, at, &value.to_be_bytes());
        word(4, MAGIC);
        word(12, self.index);
        word(20, self.fragments);
        word(92, used_at as u32);
        word(96, free_at as u32);
        word(100, end as u32);
        word(104, runs_at as u32);
        word(108, clusters_at as u32);
        word(112, self.fragments / BLOCK_FRAGMENTS as u32);
        word(116, self.inodes);
        let initialized = (self.used_inodes)
            .next_multiple_of(super::INODES_PER_BLOCK as u32)
            .max(LEAST_INITIALIZED_INODES)
            .min(self.inodes);
        word(120, initialized);
        for (length, count) in self.partial_runs().into_iter().enumerate() {
            word(52 + 4 * length, count);
        }
        for (length, count) in self.block_runs().into_iter().enumerate() {
            word(runs_at + 4 * length, count);
        }
        put(&mut bytes, 24, &self.summary().to_bytes());
        for inode in 0..self.used_inodes as usize {
            bytes[used_at + inode / 8] |= 1 << (inode % 8);
        }
        put(&mut bytes, free_at, &self.free);
        for block in 0..self.blocks() {
            if self.is_free_block(block) {
                bytes[clusters_at + block / 8] |= 1 << (block % 8);
            }
        }
        bytes
    }

    fn is_free_block(&self, block: usize) -> bool {
        self.block_bits(block).count_ones() as usize == FRAGMENTS
    }

    /// The runs of free fragments of each length, in the blocks with a used
    /// fragment. A run ends with its block.
    fn partial_runs(&self) -> [u32; FRAGMENTS] {
        let mut runs = [0; FRAGMENTS];
        for block in (0..self.blocks()).filter(|&block| !self.is_free_block(block)) {
            let bits = self.block_bits(block);
            let mut length = 0;
            // The bit after the block is clear, so it ends the last run.
            for fragment in 0..=FRAGMENTS {
                if bits & (1 << fragment) != 0 {
                    length += 1;
                } else if length > 0 {
                    runs[length] += 1;
                    length = 0;
                }
            }
        }
        runs
    }

    /// The runs of free blocks of each length, where the last count takes
    /// each longer run.
    fn block_runs(&self) -> [u32; CLUSTER_SUMMARIES + 1] {
        let mut runs = [0; CLUSTER_SUMMARIES + 1];
        let mut length = 0;
        for block in 0..=self.blocks() {
            if block < self.blocks() && self.is_free_block(block) {
                length += 1;
            } else if length > 0 {
                runs[length.min(CLUSTER_SUMMARIES)] += 1;
                length = 0;
            }
        }
        runs
    }
}

const _: () = assert!(FRAGMENT_BYTES * FRAGMENTS == BLOCK_BYTES);

#[cfg(test)]
#[path = "tests/cylinder_group_tests.rs"]
mod tests;
