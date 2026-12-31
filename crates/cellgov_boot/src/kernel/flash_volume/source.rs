//! The volume as a source of sectors.

use std::borrow::Cow;
use std::fmt;
use std::path::{Path, PathBuf};

use cellgov_install::manifest::{sha256_of, MANIFEST_FILE};
use cellgov_lv1::{SectorSource, SectorSourceError};
use cellgov_ps3_abi::format::fat::SECTOR_BYTES;

use super::geometry::{Geometry, DEV_FLASH, DEV_FLASH2, DEV_FLASH3};
use super::place::{place, Placed, Run, RunContent, DEV_FLASH3_FILE, DEV_FLASH_FILE};
use super::FlashVolumeError;
use crate::kernel::host_tree::{digest_file, holds_file, read_checked, walk, Node};

/// The volume of one region of the flash device.
///
/// The volume keeps no file content. It keeps a digest of each cluster, as
/// the `host_tree` module describes.
pub struct FlashVolume {
    geometry: Geometry,
    /// The host tree of the files. It is the empty path for a volume with no
    /// file.
    root: PathBuf,
    head: Vec<u8>,
    runs: Vec<Run>,
    /// The digest of each cluster in use, from the first cluster.
    digests: Vec<[u8; 32]>,
    identity: [u8; 32],
}

impl fmt::Debug for FlashVolume {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlashVolume")
            .field("root", &self.root)
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

impl FlashVolume {
    /// The volume of the `dev_flash` tree at `root`. Reads each file of the
    /// tree one time.
    ///
    /// # Errors
    ///
    /// Returns a [`FlashVolumeError`] in these cases:
    /// - the host cannot read a part of the tree;
    /// - the volume cannot hold the tree;
    /// - a file changes during the call.
    pub fn of_tree(root: &Path) -> Result<Self, FlashVolumeError> {
        let mut nodes = walk(root)?;
        // CellGov's own manifest is no file of the console.
        nodes.retain(|node| node.name != MANIFEST_FILE);
        Self::of_nodes(DEV_FLASH, DEV_FLASH_FILE, root, &nodes)
    }

    /// The volume of the `dev_flash3` tree at `root`. Reads each file of the
    /// tree one time.
    ///
    /// # Errors
    ///
    /// Returns [`FlashVolumeError::NoDevFlash3`] if `root` is no directory or
    /// holds no file. The other errors are those of [`Self::of_tree`].
    pub fn of_dev_flash3_tree(root: &Path) -> Result<Self, FlashVolumeError> {
        let absent = || FlashVolumeError::NoDevFlash3 {
            tree: root.to_path_buf(),
        };
        // If the host cannot tell whether the tree is there, the walk reports
        // the error.
        if root.is_file() || !root.try_exists().unwrap_or(true) {
            return Err(absent());
        }
        let nodes = walk(root)?;
        if !holds_file(&nodes) {
            return Err(absent());
        }
        Self::of_nodes(DEV_FLASH3, DEV_FLASH3_FILE, root, &nodes)
    }

    /// The volume of `geometry` with the names `nodes` of the tree at `root`.
    /// `file_attribute` is the attribute of each file.
    fn of_nodes(
        geometry: Geometry,
        file_attribute: u8,
        root: &Path,
        nodes: &[Node],
    ) -> Result<Self, FlashVolumeError> {
        let placed = place(nodes, geometry, file_attribute)?;
        let cluster_bytes = geometry.cluster_bytes();
        let mut digests = Vec::new();
        for run in &placed.runs {
            match &run.content {
                RunContent::Directory(entries) => {
                    let clusters = entries.chunks(cluster_bytes);
                    digests.extend(clusters.map(|c| sha256_of(&padded(c, cluster_bytes))));
                }
                RunContent::File { path, size } => {
                    digest_file(root, path, u64::from(*size), cluster_bytes, &mut digests)?;
                }
            }
        }
        Ok(Self::of_placed(
            geometry,
            root.to_path_buf(),
            placed,
            digests,
        ))
    }

    /// An empty volume for `/dev_flash2`.
    ///
    /// No source gives the content of this region on a console. CellGov
    /// declares the volume.
    pub fn empty_dev_flash2() -> Self {
        let placed = Placed::empty(DEV_FLASH2);
        Self::of_placed(DEV_FLASH2, PathBuf::new(), placed, Vec::new())
    }

    fn of_placed(
        geometry: Geometry,
        root: PathBuf,
        placed: Placed,
        digests: Vec<[u8; 32]>,
    ) -> Self {
        let mut identified = geometry.region_sectors.to_le_bytes().to_vec();
        identified.extend_from_slice(&placed.head);
        identified.extend(digests.iter().flatten());
        Self {
            geometry,
            root,
            head: placed.head,
            runs: placed.runs,
            digests,
            identity: sha256_of(&identified),
        }
    }

    /// The bytes from the sector `sector` of the region to the end of the head
    /// or of the cluster that holds it. The caller gives a sector of the
    /// region.
    fn bytes_at(&self, sector: u64) -> Result<Cow<'_, [u8]>, SectorSourceError> {
        let start = self.geometry.cluster_start();
        if sector < start {
            return Ok(Cow::Borrowed(&self.head[sector as usize * SECTOR_BYTES..]));
        }
        let cluster_sectors = u64::from(self.geometry.sectors_per_cluster);
        let cluster = ((sector - start) / cluster_sectors) as usize;
        let skipped = ((sector - start) % cluster_sectors) as usize * SECTOR_BYTES;
        // Free clusters, and the sectors after the volume, are zeros.
        if cluster >= self.digests.len() {
            return Ok(Cow::Owned(vec![0; self.geometry.cluster_bytes() - skipped]));
        }
        let mut bytes = self.cluster(cluster)?;
        bytes.drain(..skipped);
        Ok(Cow::Owned(bytes))
    }

    /// The bytes of the cluster `cluster`, which is in use, counted from the
    /// first cluster of the volume.
    fn cluster(&self, cluster: usize) -> Result<Vec<u8>, SectorSourceError> {
        let cluster_bytes = self.geometry.cluster_bytes();
        let run = &self.runs[self.runs.partition_point(|run| run.first <= cluster) - 1];
        let at = (cluster - run.first) * cluster_bytes;
        match &run.content {
            RunContent::Directory(entries) => {
                let end = entries.len().min(at + cluster_bytes);
                Ok(padded(&entries[at..end], cluster_bytes))
            }
            RunContent::File { path, size } => read_checked(
                &self.root,
                path,
                u64::from(*size),
                at as u64,
                cluster_bytes,
                &self.digests[cluster],
            ),
        }
    }
}

impl SectorSource for FlashVolume {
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
            let bytes = self.bytes_at(sector)?;
            let (now, later) = rest.split_at_mut(rest.len().min(bytes.len()));
            now.copy_from_slice(&bytes[..now.len()]);
            sector += (now.len() / SECTOR_BYTES) as u64;
            rest = later;
        }
        Ok(())
    }
}

/// `content` with zeros up to the end of its cluster.
fn padded(content: &[u8], cluster_bytes: usize) -> Vec<u8> {
    let mut cluster = content.to_vec();
    cluster.resize(cluster_bytes, 0);
    cluster
}
