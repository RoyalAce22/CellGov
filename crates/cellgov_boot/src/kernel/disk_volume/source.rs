//! The volume as a source of sectors.

use std::fmt;
use std::path::{Path, PathBuf};

use cellgov_install::manifest::sha256_of;
use cellgov_lv1::{SectorSource, SectorSourceError};
use cellgov_ps3_abi::format::fat::SECTOR_BYTES;
use cellgov_ps3_abi::format::ufs::{
    CylinderGroup, Inode, Summary, Superblock, BACKUP_FRAGMENT, BLOCK_BYTES, BLOCK_FRAGMENTS,
    FRAGMENT_BYTES, GROUP_FRAGMENT, INODES_PER_BLOCK, INODE_BYTES, INODE_FRAGMENT, MODE_DIRECTORY,
    SUPERBLOCK_FRAGMENT,
};

use super::geometry::{Geometry, BLOCK_SECTORS, DEV_HDD0};
use super::place::{place, Placed, Run, RunContent};
use super::DiskVolumeError;
use crate::kernel::host_tree::{digest_file, read_checked, walk};

/// The volume of the region of the disk that holds `/dev_hdd0`.
///
/// The volume keeps no file content. It keeps a digest of each block of a
/// file, as [`host_tree`](crate::kernel::host_tree) describes.
pub struct DiskVolume {
    geometry: Geometry,
    /// The host tree of the files.
    root: PathBuf,
    superblock: Vec<u8>,
    /// The summary of each cylinder group, in order.
    summaries: Vec<u8>,
    placed: Placed,
    /// The digest of each block of the files, in the order of the files.
    digests: Vec<[u8; 32]>,
    identity: [u8; 32],
}

impl fmt::Debug for DiskVolume {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DiskVolume")
            .field("root", &self.root)
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

impl DiskVolume {
    /// The volume of the `/dev_hdd0` tree at `root`. Reads each file of the
    /// tree one time.
    ///
    /// # Errors
    ///
    /// Returns a [`DiskVolumeError`] in these cases:
    /// - the host cannot read a part of the tree;
    /// - the volume cannot hold the tree;
    /// - a file changes during the call.
    pub fn of_tree(root: &Path) -> Result<Self, DiskVolumeError> {
        Self::of_geometry(DEV_HDD0, root)
    }

    /// The volume of `geometry` with the tree at `root`.
    pub(super) fn of_geometry(geometry: Geometry, root: &Path) -> Result<Self, DiskVolumeError> {
        let placed = place(&walk(root)?, geometry)?;
        let mut digests = Vec::new();
        for (path, size) in &placed.files {
            digest_file(root, path, *size, BLOCK_BYTES, &mut digests)?;
        }
        let summaries = geometry.summaries(|group| {
            let inodes = placed.inodes_of(geometry, group);
            let runs = placed.runs_of(geometry, group);
            (!inodes.is_empty() || !runs.is_empty()).then(|| placed.map_of(geometry, group))
        });
        let mut total = Summary::default();
        for &summary in &summaries {
            total += summary;
        }
        let superblock = Superblock {
            fragments: geometry.fragments,
            data_fragments: geometry.data_fragments(),
            groups: geometry.groups as u32,
            group_fragments: geometry.group_fragments as u32,
            group_inodes: geometry.group_inodes as u32,
            group_bytes: geometry.group_bytes() as u32,
            summary_fragment: geometry.data_start(),
            summary_bytes: geometry.summary_bytes() as u32,
            total,
        }
        .to_bytes();
        let identity = identity(geometry, &superblock, &placed, &digests);
        Ok(Self {
            geometry,
            root: root.to_path_buf(),
            superblock,
            summaries: summaries.into_iter().flat_map(Summary::to_bytes).collect(),
            placed,
            digests,
            identity,
        })
    }

    /// The bytes of the block that starts at the fragment `first`, or fewer
    /// where zeros follow.
    fn block(&self, first: u64) -> Result<Vec<u8>, SectorSourceError> {
        let geometry = self.geometry;
        if first >= geometry.fragments {
            return Ok(Vec::new());
        }
        if first == SUPERBLOCK_FRAGMENT {
            return Ok(self.superblock.clone());
        }
        let group = first / geometry.group_fragments;
        let inside = first % geometry.group_fragments;
        match inside {
            BACKUP_FRAGMENT => return Ok(self.superblock.clone()),
            GROUP_FRAGMENT => return Ok(self.placed.map_of(geometry, group).to_bytes()),
            _ => {}
        }
        if (INODE_FRAGMENT..geometry.data_start()).contains(&inside) {
            let block = (inside - INODE_FRAGMENT) / BLOCK_FRAGMENTS;
            let inodes = self.placed.inodes_of(geometry, group);
            let inodes = inodes.chunks(INODES_PER_BLOCK).nth(block as usize);
            return Ok(inode_bytes(inodes.unwrap_or_default()));
        }
        if group == 0 && (geometry.data_start()..geometry.first_data()).contains(&inside) {
            let at = (inside - geometry.data_start()) as usize * FRAGMENT_BYTES;
            let part = self.summaries.chunks(BLOCK_BYTES).nth(at / BLOCK_BYTES);
            return Ok(part.unwrap_or_default().to_vec());
        }
        let runs = &self.placed.runs;
        let run = runs[..runs.partition_point(|run| run.first <= first)].last();
        match run {
            Some(run) if first < run.first + run.fragments => self.run_block(run, first),
            _ => Ok(Vec::new()),
        }
    }

    /// The bytes of the block of `run` that starts at the fragment `first`.
    fn run_block(&self, run: &Run, first: u64) -> Result<Vec<u8>, SectorSourceError> {
        let index = (first - run.first) / BLOCK_FRAGMENTS;
        match &run.content {
            RunContent::Bytes(bytes) => Ok(bytes.clone()),
            RunContent::File {
                file,
                block,
                digest,
            } => {
                let (path, size) = &self.placed.files[*file];
                read_checked(
                    &self.root,
                    path,
                    *size,
                    (block + index) * BLOCK_BYTES as u64,
                    BLOCK_BYTES,
                    &self.digests[digest + index as usize],
                )
            }
        }
    }
}

impl SectorSource for DiskVolume {
    fn identity(&self) -> [u8; 32] {
        self.identity
    }

    fn read(&self, start: u64, sectors: &mut [u8]) -> Result<(), SectorSourceError> {
        let region_sectors = self.geometry.region_sectors;
        let count = (sectors.len() / SECTOR_BYTES) as u64;
        if start
            .checked_add(count)
            .is_none_or(|end| end > region_sectors)
        {
            return Err(SectorSourceError::PastEnd {
                sector: start.max(region_sectors),
            });
        }
        let mut sector = start;
        let mut rest = sectors;
        while !rest.is_empty() {
            let skipped = (sector % BLOCK_SECTORS) as usize * SECTOR_BYTES;
            let mut bytes = self.block(sector / BLOCK_SECTORS * BLOCK_FRAGMENTS)?;
            bytes.resize(BLOCK_BYTES, 0);
            let (now, later) = rest.split_at_mut(rest.len().min(BLOCK_BYTES - skipped));
            now.copy_from_slice(&bytes[skipped..skipped + now.len()]);
            sector += (now.len() / SECTOR_BYTES) as u64;
            rest = later;
        }
        Ok(())
    }
}

impl Placed {
    /// The inodes of the group `group`, from its first one to the last one in
    /// use. Those of the first group start with the two that hold nothing.
    fn inodes_of(&self, geometry: Geometry, group: u64) -> &[Inode] {
        let mut inodes = self.inodes.chunks(geometry.group_inodes as usize);
        inodes.nth(group as usize).unwrap_or_default()
    }

    /// The runs of the group `group`. No run is in two groups.
    fn runs_of(&self, geometry: Geometry, group: u64) -> &[Run] {
        let from = |group: u64| {
            let first = group * geometry.group_fragments;
            self.runs.partition_point(|run| run.first < first)
        };
        &self.runs[from(group)..from(group + 1)]
    }

    /// The map of the group `group`.
    fn map_of(&self, geometry: Geometry, group: u64) -> CylinderGroup {
        let inodes = self.inodes_of(geometry, group);
        let directories = inodes.iter().filter(|i| i.mode & MODE_DIRECTORY != 0);
        let mut map = geometry.empty_group(group, inodes.len() as u32, directories.count() as u32);
        for run in self.runs_of(geometry, group) {
            let first = run.first % geometry.group_fragments;
            map.set_free(first as u32, run.fragments as u32, false);
        }
        map
    }
}

fn inode_bytes(inodes: &[Inode]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(inodes.len() * INODE_BYTES);
    for inode in inodes {
        // The first two inodes of the volume hold nothing.
        bytes.extend(match inode.mode {
            0 => [0; INODE_BYTES],
            _ => inode.to_bytes(),
        });
    }
    bytes
}

/// The digest of all that decides the bytes of the volume.
fn identity(
    geometry: Geometry,
    superblock: &[u8],
    placed: &Placed,
    digests: &[[u8; 32]],
) -> [u8; 32] {
    let mut identified = geometry.region_sectors.to_le_bytes().to_vec();
    identified.extend_from_slice(superblock);
    // An inode tells its blocks, so the place of each run is in the digest.
    identified.extend(inode_bytes(&placed.inodes));
    for run in &placed.runs {
        if let RunContent::Bytes(bytes) = &run.content {
            identified.extend_from_slice(bytes);
        }
    }
    identified.extend(digests.iter().flatten());
    sha256_of(&identified)
}
