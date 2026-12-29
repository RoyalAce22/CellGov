//! Why CellGov made no volume of the disk from a tree.

use cellgov_lv1::SectorSourceError;

use crate::kernel::host_tree::HostTreeError;

/// Why a tree gives no volume of the disk.
///
/// A `path` is a path inside the tree, with `/` between its names. The root
/// of the tree is the empty path.
#[derive(Debug, thiserror::Error)]
pub enum DiskVolumeError {
    /// The tree gave no list of its names.
    #[error(transparent)]
    Tree(#[from] HostTreeError),
    /// A name has more bytes than a directory entry holds.
    #[error("the name of {path} has {bytes} bytes, and the volume holds at most {limit}")]
    LongName {
        /// The entry.
        path: String,
        /// The bytes of its name in UTF-8.
        bytes: usize,
        /// The largest number of bytes.
        limit: usize,
    },
    /// A directory holds more directories than its inode can count.
    #[error("the directory {path:?} holds more than {limit} directories")]
    Links {
        /// The directory.
        path: String,
        /// The largest number of directories.
        limit: u16,
    },
    /// A file has more bytes than the volume gives to one file.
    #[error("{path} has {size} bytes, and a file of the volume has at most {limit}")]
    FileSize {
        /// The file.
        path: String,
        /// Its bytes.
        size: u64,
        /// The largest number of bytes.
        limit: u64,
    },
    /// The inodes or the blocks of the volume do not hold the tree.
    #[error("the volume has no room for {path}")]
    Full {
        /// The first file or directory that does not fit.
        path: String,
    },
    /// A file changed while CellGov made the volume, or the host did not
    /// give its bytes.
    #[error(transparent)]
    Content(#[from] SectorSourceError),
}
