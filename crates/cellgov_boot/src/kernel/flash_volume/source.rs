//! The volume as a source of sectors.

use std::borrow::Cow;
use std::fmt;
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use cellgov_install::manifest::{sha256_of, MANIFEST_FILE};
use cellgov_lv1::{SectorSource, SectorSourceError};
use cellgov_ps3_abi::format::fat::SECTOR_BYTES;

use super::geometry::{Geometry, DEV_FLASH, DEV_FLASH2, DEV_FLASH3};
use super::place::{place, Placed, Run, RunContent};
use super::tree::{holds_file, host_path, walk, Node};
use super::FlashVolumeError;

/// The volume of one region of the flash device.
///
/// The volume keeps no file content. It keeps a digest of each cluster, and
/// reads a file again for each read of its sectors. A read whose bytes do
/// not match their digest gives no bytes, so a run never sees a tree other
/// than the one it started with.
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
        Self::of_nodes(DEV_FLASH, root, &nodes)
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
        Self::of_nodes(DEV_FLASH3, root, &nodes)
    }

    /// The volume of `geometry` with the names `nodes` of the tree at `root`.
    fn of_nodes(geometry: Geometry, root: &Path, nodes: &[Node]) -> Result<Self, FlashVolumeError> {
        let placed = place(nodes, geometry)?;
        let cluster_bytes = geometry.cluster_bytes();
        let mut digests = Vec::new();
        for run in &placed.runs {
            match &run.content {
                RunContent::Directory(entries) => {
                    let clusters = entries.chunks(cluster_bytes);
                    digests.extend(clusters.map(|c| sha256_of(&padded(c, cluster_bytes))));
                }
                RunContent::File { path, size } => {
                    digest_file(root, path, *size, cluster_bytes, &mut digests)?;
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
            RunContent::File { path, size } => {
                let mut file = open(&self.root, path)?;
                file.seek(SeekFrom::Start(at as u64))
                    .map_err(|error| host_refusal(path, &error))?;
                let bytes = read_cluster(&mut file, path, *size as usize - at, cluster_bytes)?;
                if sha256_of(&bytes) != self.digests[cluster] {
                    return Err(changed(path));
                }
                Ok(bytes)
            }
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

/// Puts the digest of each cluster of the file `path` at the end of
/// `digests`. The file has `size` bytes, and a cluster has `cluster_bytes`
/// bytes.
pub(super) fn digest_file(
    root: &Path,
    path: &str,
    size: u32,
    cluster_bytes: usize,
    digests: &mut Vec<[u8; 32]>,
) -> Result<(), SectorSourceError> {
    let mut file = open(root, path)?;
    let size = size as usize;
    for at in (0..size).step_by(cluster_bytes) {
        let cluster = read_cluster(&mut file, path, size - at, cluster_bytes)?;
        digests.push(sha256_of(&cluster));
    }
    // A longer file than the walk saw is another tree.
    match file.read(&mut [0]) {
        Ok(0) => Ok(()),
        Ok(_) => Err(changed(path)),
        Err(error) => Err(host_refusal(path, &error)),
    }
}

/// The next cluster of `file`, which has `left` bytes left.
fn read_cluster(
    file: &mut File,
    path: &str,
    left: usize,
    cluster_bytes: usize,
) -> Result<Vec<u8>, SectorSourceError> {
    let mut bytes = vec![0; cluster_bytes];
    file.read_exact(&mut bytes[..left.min(cluster_bytes)])
        .map_err(|error| host_refusal(path, &error))?;
    Ok(bytes)
}

fn open(root: &Path, path: &str) -> Result<File, SectorSourceError> {
    File::open(host_path(root, path)).map_err(|error| host_refusal(path, &error))
}

/// `content` with zeros up to the end of its cluster.
fn padded(content: &[u8], cluster_bytes: usize) -> Vec<u8> {
    let mut cluster = content.to_vec();
    cluster.resize(cluster_bytes, 0);
    cluster
}

fn changed(path: &str) -> SectorSourceError {
    SectorSourceError::Changed {
        name: path.to_owned(),
    }
}

/// The refusal for the host error `error` of the file `path`. A missing or a
/// shorter file is a changed one.
fn host_refusal(path: &str, error: &std::io::Error) -> SectorSourceError {
    match error.kind() {
        ErrorKind::NotFound | ErrorKind::UnexpectedEof => changed(path),
        _ => SectorSourceError::Unreadable {
            name: path.to_owned(),
            reason: error.to_string(),
        },
    }
}
