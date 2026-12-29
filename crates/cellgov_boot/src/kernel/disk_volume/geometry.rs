//! The sizes of the parts of the volume, which follow from the size of the
//! region.

use cellgov_ps3_abi::format::fat::SECTOR_BYTES;
use cellgov_ps3_abi::format::ufs::{
    cylinder_group_bytes, CylinderGroup, Summary, BACKUP_FRAGMENT, BLOCK_BYTES, BLOCK_FRAGMENTS,
    BYTES_PER_INODE, FRAGMENT_BYTES, INODES_PER_BLOCK, INODE_FRAGMENT, SUMMARY_BYTES,
};
use cellgov_ps3_abi::lv1::disk_region::DEV_HDD0_REGION_SECTORS;

/// The sectors of one fragment.
pub(super) const FRAGMENT_SECTORS: u64 = (FRAGMENT_BYTES / SECTOR_BYTES) as u64;

/// The sectors of one block.
pub(super) const BLOCK_SECTORS: u64 = (BLOCK_BYTES / SECTOR_BYTES) as u64;

/// The geometry of the `/dev_hdd0` volume.
pub(super) const DEV_HDD0: Geometry = Geometry::of_region(DEV_HDD0_REGION_SECTORS);

/// The sizes of a volume that starts at the first sector of its region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Geometry {
    /// The sectors of the region.
    pub region_sectors: u64,
    /// The fragments of the volume.
    pub fragments: u64,
    /// The cylinder groups.
    pub groups: u64,
    /// The fragments of each group but the last one, a multiple of the
    /// fragments of a block.
    pub group_fragments: u64,
    /// The inodes of each group.
    pub group_inodes: u64,
}

impl Geometry {
    /// The geometry for a region of `region_sectors` sectors.
    ///
    /// Each group is as large as its map allows, because the map must fit in
    /// one block. It is smaller when the last group has no room for its own
    /// inodes.
    ///
    /// # Panics
    ///
    /// Panics if the region is too small for a volume.
    pub const fn of_region(region_sectors: u64) -> Self {
        let fragments = region_sectors / FRAGMENT_SECTORS;
        // A map of one block has a bit for each fragment.
        let mut group_fragments = (BLOCK_BYTES * 8) as u64;
        if group_fragments > fragments {
            group_fragments = fragments / BLOCK_FRAGMENTS * BLOCK_FRAGMENTS;
        }
        loop {
            assert!(group_fragments > 0, "no volume fits in the region");
            let group_inodes = inodes_of(group_fragments);
            let geometry = Self {
                region_sectors,
                fragments,
                groups: fragments.div_ceil(group_fragments),
                group_fragments,
                group_inodes,
            };
            let map = cylinder_group_bytes(group_inodes as usize, group_fragments as usize);
            let last = fragments % group_fragments;
            let holds_last = last == 0 || last >= geometry.data_start();
            if map <= BLOCK_BYTES && holds_last && geometry.first_data() < group_fragments {
                return geometry;
            }
            group_fragments -= BLOCK_FRAGMENTS;
        }
    }

    /// The first fragment of a group after its inodes.
    pub const fn data_start(&self) -> u64 {
        INODE_FRAGMENT + self.group_inodes / INODES_PER_BLOCK as u64 * BLOCK_FRAGMENTS
    }

    /// The bytes of the summaries of the groups, in whole fragments.
    pub const fn summary_bytes(&self) -> u64 {
        (self.groups * SUMMARY_BYTES as u64).next_multiple_of(FRAGMENT_BYTES as u64)
    }

    /// The first fragment after the summaries, which follow the inodes of the
    /// first group.
    pub const fn first_data(&self) -> u64 {
        self.data_start() + self.summary_bytes() / FRAGMENT_BYTES as u64
    }

    /// The inodes of the volume.
    pub const fn inodes(&self) -> u64 {
        self.groups * self.group_inodes
    }

    /// The fragments of the group `group`.
    pub fn fragments_of(&self, group: u64) -> u64 {
        (self.fragments - group * self.group_fragments).min(self.group_fragments)
    }

    /// The bytes of the map of a group, in whole fragments.
    pub fn group_bytes(&self) -> u64 {
        let bytes = cylinder_group_bytes(self.group_inodes as usize, self.group_fragments as usize);
        (bytes as u64).next_multiple_of(FRAGMENT_BYTES as u64)
    }

    /// The fragments of the volume that can hold files and directories. The
    /// count leaves out these parts:
    /// - the first sectors of the volume;
    /// - the parts of each group from its copy of the superblock to its inodes;
    /// - the summaries.
    pub fn data_fragments(&self) -> u64 {
        self.fragments
            - BACKUP_FRAGMENT
            - self.groups * (self.data_start() - BACKUP_FRAGMENT)
            - self.summary_bytes() / FRAGMENT_BYTES as u64
    }

    /// The map of the group `group` before a file or a directory takes a
    /// fragment. The first `used_inodes` inodes of the group are in use, and
    /// `directories` of them are directories.
    pub fn empty_group(&self, group: u64, used_inodes: u32, directories: u32) -> CylinderGroup {
        let fragments = self.fragments_of(group);
        let mut map = CylinderGroup::new(
            group as u32,
            self.group_inodes as u32,
            used_inodes,
            directories,
            self.group_fragments as u32,
            fragments as u32,
        );
        let data = if group == 0 {
            self.first_data()
        } else {
            // In each other group, the fragments before the superblock copy are free.
            map.set_free(0, BACKUP_FRAGMENT as u32, true);
            self.data_start()
        };
        map.set_free(data as u32, (fragments - data) as u32, true);
        map
    }

    /// The first block at or after the fragment `fragment` that a file or a
    /// directory can take, or `None` when no block of the volume is left.
    pub fn data_block_from(&self, fragment: u64) -> Option<u64> {
        let mut block = fragment.next_multiple_of(BLOCK_FRAGMENTS);
        let group = block / self.group_fragments;
        let inside = block % self.group_fragments;
        if group == 0 && inside < self.first_data() {
            block = self.first_data().next_multiple_of(BLOCK_FRAGMENTS);
        } else if (BACKUP_FRAGMENT..self.data_start()).contains(&inside) {
            block = group * self.group_fragments + self.data_start();
        }
        (block + BLOCK_FRAGMENTS <= self.fragments).then_some(block)
    }

    /// The summary of each group, where `map` gives the map of a group that
    /// is not empty.
    pub fn summaries(&self, map: impl Fn(u64) -> Option<CylinderGroup>) -> Vec<Summary> {
        // Each empty group between the first and the last one has the same summary.
        let mut middle = None;
        (0..self.groups)
            .map(|group| match map(group) {
                Some(map) => map.summary(),
                None if group == 0 || group + 1 == self.groups => {
                    self.empty_group(group, 0, 0).summary()
                }
                None => *middle.get_or_insert_with(|| self.empty_group(group, 0, 0).summary()),
            })
            .collect()
    }
}

/// The inodes of a group of `group_fragments` fragments, in whole blocks.
const fn inodes_of(group_fragments: u64) -> u64 {
    (group_fragments * FRAGMENT_BYTES as u64)
        .div_ceil(BYTES_PER_INODE)
        .next_multiple_of(INODES_PER_BLOCK as u64)
}
