//! The volume as a source of sectors.

use std::borrow::Cow;
use std::fmt;
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use cellgov_install::manifest::sha256_of;
use cellgov_lv1::{SectorSource, SectorSourceError};
use cellgov_ps3_abi::format::fat::SECTOR_BYTES;
use cellgov_ps3_abi::lv1::storage_device_read::DEV_FLASH_REGION_SECTORS;

use super::place::{place, Run, RunContent, CLUSTER_BYTES, CLUSTER_START, TOTAL_SECTORS};
use super::tree::{host_path, walk};
use super::FlashVolumeError;

const CLUSTER_SECTORS: u64 = (CLUSTER_BYTES / SECTOR_BYTES) as u64;

/// The `/dev_flash` volume of an installed firmware tree.
///
/// The volume keeps no file content. It keeps a digest of each cluster, and
/// reads a file again for each read of its sectors. A read whose bytes do
/// not match their digest gives no bytes, so a run never sees a tree other
/// than the one it started with.
pub struct FlashVolume {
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
        let placed = place(&walk(root)?)?;
        let mut digests = Vec::new();
        for run in &placed.runs {
            match &run.content {
                RunContent::Directory(entries) => {
                    digests.extend(entries.chunks(CLUSTER_BYTES).map(|c| sha256_of(&padded(c))));
                }
                RunContent::File { path, size } => {
                    digest_file(root, path, *size, &mut digests)?;
                }
            }
        }
        let mut identified = DEV_FLASH_REGION_SECTORS.to_le_bytes().to_vec();
        identified.extend_from_slice(&placed.head);
        identified.extend(digests.iter().flatten());
        Ok(Self {
            root: root.to_path_buf(),
            head: placed.head,
            runs: placed.runs,
            digests,
            identity: sha256_of(&identified),
        })
    }

    /// The bytes from the sector `sector` of the region to the end of the head
    /// or of the cluster that holds it. The caller gives a sector of the
    /// region.
    fn bytes_at(&self, sector: u64) -> Result<Cow<'_, [u8]>, SectorSourceError> {
        if sector < CLUSTER_START {
            return Ok(Cow::Borrowed(&self.head[sector as usize * SECTOR_BYTES..]));
        }
        let cluster = ((sector - CLUSTER_START) / CLUSTER_SECTORS) as usize;
        let skipped = ((sector - CLUSTER_START) % CLUSTER_SECTORS) as usize * SECTOR_BYTES;
        if sector >= TOTAL_SECTORS || cluster >= self.digests.len() {
            return Ok(Cow::Owned(vec![0; CLUSTER_BYTES - skipped]));
        }
        let mut bytes = self.cluster(cluster)?;
        bytes.drain(..skipped);
        Ok(Cow::Owned(bytes))
    }

    /// The bytes of the cluster `cluster`, which is in use, counted from the
    /// first cluster of the volume.
    fn cluster(&self, cluster: usize) -> Result<Vec<u8>, SectorSourceError> {
        let run = &self.runs[self.runs.partition_point(|run| run.first <= cluster) - 1];
        let at = (cluster - run.first) * CLUSTER_BYTES;
        match &run.content {
            RunContent::Directory(entries) => {
                let end = entries.len().min(at + CLUSTER_BYTES);
                Ok(padded(&entries[at..end]))
            }
            RunContent::File { path, size } => {
                let mut file = open(&self.root, path)?;
                file.seek(SeekFrom::Start(at as u64))
                    .map_err(|error| host_refusal(path, &error))?;
                let bytes = read_cluster(&mut file, path, *size as usize - at)?;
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
        let count = (sectors.len() / SECTOR_BYTES) as u64;
        if start
            .checked_add(count)
            .is_none_or(|end| end > DEV_FLASH_REGION_SECTORS)
        {
            return Err(SectorSourceError::PastEnd {
                sector: start.max(DEV_FLASH_REGION_SECTORS),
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

/// Puts the digest of each cluster of the file `path` of `size` bytes at the
/// end of `digests`.
pub(super) fn digest_file(
    root: &Path,
    path: &str,
    size: u32,
    digests: &mut Vec<[u8; 32]>,
) -> Result<(), SectorSourceError> {
    let mut file = open(root, path)?;
    let size = size as usize;
    for at in (0..size).step_by(CLUSTER_BYTES) {
        digests.push(sha256_of(&read_cluster(&mut file, path, size - at)?));
    }
    // A longer file than the walk saw is another tree.
    match file.read(&mut [0]) {
        Ok(0) => Ok(()),
        Ok(_) => Err(changed(path)),
        Err(error) => Err(host_refusal(path, &error)),
    }
}

/// The next cluster of `file`, which has `left` bytes left.
fn read_cluster(file: &mut File, path: &str, left: usize) -> Result<Vec<u8>, SectorSourceError> {
    let mut bytes = vec![0; CLUSTER_BYTES];
    file.read_exact(&mut bytes[..left.min(CLUSTER_BYTES)])
        .map_err(|error| host_refusal(path, &error))?;
    Ok(bytes)
}

fn open(root: &Path, path: &str) -> Result<File, SectorSourceError> {
    File::open(host_path(root, path)).map_err(|error| host_refusal(path, &error))
}

/// `content` with zeros up to the end of its cluster.
fn padded(content: &[u8]) -> Vec<u8> {
    let mut cluster = content.to_vec();
    cluster.resize(CLUSTER_BYTES, 0);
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
