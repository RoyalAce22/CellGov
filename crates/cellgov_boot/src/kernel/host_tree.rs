//! The names, the sizes and the content of the files of a host tree, for the
//! volumes that CellGov generates and for [`super::program_paths`].
//!
//! A volume keeps a digest of each unit of a file, and reads the file again
//! for each read of its sectors. A read whose bytes do not match their digest
//! gives no bytes, so a run never sees a tree other than the one it started
//! with.

use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use cellgov_install::manifest::sha256_of;
use cellgov_lv1::SectorSourceError;
use cellgov_ps3_abi::lv2::fs::CELL_FS_MAX_PATH_LENGTH;

/// The most directories in one path of a tree. The walk and the placement
/// recurse once for each.
///
/// Each name takes at least 2 bytes of a path, with its `/`. So the path of
/// a deeper directory is longer than [`CELL_FS_MAX_PATH_LENGTH`], and no
/// program can open it.
pub(super) const DEPTH_LIMIT: usize = CELL_FS_MAX_PATH_LENGTH / 2;

/// Why a tree gives no list of its names.
///
/// A `path` that is a [`String`] is a path inside the tree, with `/` between
/// its names.
#[derive(Debug, thiserror::Error)]
pub enum HostTreeError {
    /// The host did not list a directory of the tree.
    #[error("list {}: {source}", path.display())]
    List {
        /// The host path of the directory.
        path: PathBuf,
        /// The underlying failure.
        source: std::io::Error,
    },
    /// The host did not tell the kind, the size or the first bytes of an
    /// entry.
    #[error("inspect {}: {source}", path.display())]
    Inspect {
        /// The host path of the entry.
        path: PathBuf,
        /// The underlying failure.
        source: std::io::Error,
    },
    /// An entry is a link or another special file.
    #[error("{path} is neither a file nor a directory")]
    Special {
        /// The entry.
        path: String,
    },
    /// A name is not Unicode.
    #[error("the name of {path} is not Unicode")]
    NotUnicode {
        /// The entry, with a replacement for each part that is not Unicode.
        path: String,
    },
    /// A path of the tree has too many directories.
    #[error("{path} is more than {limit} directories deep")]
    Deep {
        /// The first directory that is too deep.
        path: String,
        /// The largest number of directories in a path.
        limit: usize,
    },
}

/// One name of a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Node {
    /// The name, as the host gives it.
    pub name: String,
    /// What the name is.
    pub kind: NodeKind,
}

/// What a name of a directory is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum NodeKind {
    /// A file of this many bytes.
    File(u64),
    /// A directory with these names, in no fixed order.
    Directory(Vec<Node>),
}

/// The path of `name` in the directory `parent` of the tree. The root is
/// the empty path.
pub(super) fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// The host path of `path`, which [`join`] made, below `root`.
pub(super) fn host_path(root: &Path, path: &str) -> PathBuf {
    let mut host = root.to_path_buf();
    host.extend(path.split('/'));
    host
}

/// Whether `nodes` or a directory below them holds a file.
pub(super) fn holds_file(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match &node.kind {
        NodeKind::File(_) => true,
        NodeKind::Directory(nodes) => holds_file(nodes),
    })
}

/// The names below `root`.
///
/// # Errors
///
/// Returns a [`HostTreeError`] in these cases:
/// - the host does not list a directory or inspect an entry;
/// - an entry is a link or another special file;
/// - a name is not Unicode;
/// - a path has more than [`DEPTH_LIMIT`] directories.
pub(super) fn walk(root: &Path) -> Result<Vec<Node>, HostTreeError> {
    directory(root, "", 0)
}

/// The names of the directory `path` and those below it. `depth` is the
/// number of directories in `path`.
fn directory(host: &Path, path: &str, depth: usize) -> Result<Vec<Node>, HostTreeError> {
    let mut nodes = names_of(host, path)?;
    for node in &mut nodes {
        if let NodeKind::Directory(below) = &mut node.kind {
            let inside = join(path, &node.name);
            if depth == DEPTH_LIMIT {
                return Err(HostTreeError::Deep {
                    path: inside,
                    limit: DEPTH_LIMIT,
                });
            }
            *below = directory(&host.join(&node.name), &inside, depth + 1)?;
        }
    }
    Ok(nodes)
}

/// The names of the directory `path`, each directory with no names yet.
///
/// The host's records of an entry take some kilobytes of the stack. In a
/// function of their own, they do not stay there for each directory of a
/// deep path.
#[inline(never)]
fn names_of(host: &Path, path: &str) -> Result<Vec<Node>, HostTreeError> {
    let list = |source| HostTreeError::List {
        path: host.to_path_buf(),
        source,
    };
    let mut nodes = Vec::new();
    for entry in std::fs::read_dir(host).map_err(list)? {
        let entry = entry.map_err(list)?;
        let at = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return Err(HostTreeError::NotUnicode {
                path: join(path, &name.to_string_lossy()),
            });
        };
        let metadata = std::fs::symlink_metadata(&at).map_err(|source| HostTreeError::Inspect {
            path: at.clone(),
            source,
        })?;
        let kind = if metadata.is_file() {
            NodeKind::File(metadata.len())
        } else if metadata.is_dir() {
            NodeKind::Directory(Vec::new())
        } else {
            return Err(HostTreeError::Special {
                path: join(path, name),
            });
        };
        nodes.push(Node {
            name: name.to_owned(),
            kind,
        });
    }
    Ok(nodes)
}

/// Puts the digest of each unit of `unit_bytes` bytes of the file `path` at
/// the end of `digests`. The file has `size` bytes, and zeros fill its last
/// unit.
///
/// # Errors
///
/// Returns [`SectorSourceError::Changed`] if the file is not there or has
/// another size, and [`SectorSourceError::Unreadable`] for another host error.
pub(super) fn digest_file(
    root: &Path,
    path: &str,
    size: u64,
    unit_bytes: usize,
    digests: &mut Vec<[u8; 32]>,
) -> Result<(), SectorSourceError> {
    let mut file = open(root, path)?;
    for at in (0..size).step_by(unit_bytes) {
        let unit = read_unit(&mut file, path, size - at, unit_bytes)?;
        digests.push(sha256_of(&unit));
    }
    // A longer file than the walk saw is another tree.
    match file.read(&mut [0]) {
        Ok(0) => Ok(()),
        Ok(_) => Err(changed(path)),
        Err(error) => Err(host_refusal(path, &error)),
    }
}

/// The unit of `unit_bytes` bytes at the byte `at` of the file `path`, which
/// had `size` bytes and the digest `digest` for this unit.
///
/// # Errors
///
/// Returns [`SectorSourceError::Changed`] if the file does not hold the unit
/// of the digest, and [`SectorSourceError::Unreadable`] for another host error.
pub(super) fn read_checked(
    root: &Path,
    path: &str,
    size: u64,
    at: u64,
    unit_bytes: usize,
    digest: &[u8; 32],
) -> Result<Vec<u8>, SectorSourceError> {
    let mut file = open(root, path)?;
    file.seek(SeekFrom::Start(at))
        .map_err(|error| host_refusal(path, &error))?;
    let bytes = read_unit(&mut file, path, size - at, unit_bytes)?;
    if sha256_of(&bytes) != *digest {
        return Err(changed(path));
    }
    Ok(bytes)
}

/// The next unit of `file`, which has `left` bytes left.
fn read_unit(
    file: &mut File,
    path: &str,
    left: u64,
    unit_bytes: usize,
) -> Result<Vec<u8>, SectorSourceError> {
    let mut bytes = vec![0; unit_bytes];
    let held = usize::try_from(left).map_or(unit_bytes, |left| left.min(unit_bytes));
    file.read_exact(&mut bytes[..held])
        .map_err(|error| host_refusal(path, &error))?;
    Ok(bytes)
}

fn open(root: &Path, path: &str) -> Result<File, SectorSourceError> {
    File::open(host_path(root, path)).map_err(|error| host_refusal(path, &error))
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
