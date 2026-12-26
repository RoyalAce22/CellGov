//! Why CellGov made no volume of the flash device from a tree.

use std::path::PathBuf;

use cellgov_lv1::SectorSourceError;

/// Why a tree gives no volume of the flash device.
///
/// A `path` that is a [`String`] is a path inside the tree, with `/` between
/// its names.
#[derive(Debug, thiserror::Error)]
pub enum FlashVolumeError {
    /// The installed firmware has no file for `/dev_flash3`. An empty volume
    /// is not the console's, so CellGov makes none.
    #[error(
        "no file of /dev_flash3 at {}; install the firmware again with `cellgov firmware install \
         <PS3UPDAT.PUP> --force`, which reports whether the PUP carries a dev_flash3_* package",
        tree.display()
    )]
    NoDevFlash3 {
        /// The host path of the tree.
        tree: PathBuf,
    },
    /// The host did not list a directory of the tree.
    #[error("list {}: {source}", path.display())]
    List {
        /// The host path of the directory.
        path: PathBuf,
        /// The underlying failure.
        source: std::io::Error,
    },
    /// The host did not tell the kind or the size of an entry.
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
    /// A name that the volume does not take, for one of these reasons:
    /// - The LV2 kernel's directory writer refuses one of its characters.
    /// - It has a character that is not ASCII, which the writer can convert
    ///   and CellGov does not.
    /// - It starts or ends with a full stop or a space.
    #[error("the volume cannot hold the name of {path}")]
    Name {
        /// The entry.
        path: String,
    },
    /// A name has more characters than a long name can hold.
    #[error(
        "the name of {path} has {characters} characters, and the volume holds at most {limit}"
    )]
    LongName {
        /// The entry.
        path: String,
        /// The characters of its name.
        characters: usize,
        /// The largest number of characters.
        limit: usize,
    },
    /// Two names of a directory have the same short name, and the kernel
    /// gives neither a numeric tail.
    #[error("{path} has the same short name as another entry of its directory")]
    SameShortName {
        /// The second entry in the order of the names.
        path: String,
    },
    /// Other entries of the directory have each numeric tail for the short
    /// name.
    #[error("no numeric tail is left for the short name of {path}")]
    NoNumericTail {
        /// The entry.
        path: String,
    },
    /// The names of the root directory do not fit in its entries.
    #[error("the root directory needs {entries} entries, and it holds {limit}")]
    RootFull {
        /// The entries that the names need, with the one that ends the list.
        entries: usize,
        /// The entries of the root directory.
        limit: usize,
    },
    /// A file has more bytes than its directory entry can tell.
    #[error("{path} has {size} bytes, and a file of the volume has at most 4294967295")]
    FileSize {
        /// The file.
        path: String,
        /// Its bytes.
        size: u64,
    },
    /// The clusters of the volume do not hold the tree.
    #[error("the volume has no room for {path}: it needs {needed} clusters, and {left} are left")]
    Full {
        /// The first file or directory that does not fit.
        path: String,
        /// The clusters that it needs.
        needed: u64,
        /// The clusters that are left.
        left: u64,
    },
    /// A file changed while CellGov made the volume, or the host did not
    /// give its bytes.
    #[error(transparent)]
    Content(#[from] SectorSourceError),
}
