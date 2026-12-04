//! The store-layer failures every installer and uninstaller shares.
//!
//! An installer error wraps [`StoreError`] as `#[error(transparent)]`,
//! so a store refusal prints the same text and `source()` chain from
//! every command.

use std::path::{Path, PathBuf};

/// A store-layer failure: the root, the lock, the key, the record or a
/// filesystem operation.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The pre-store check refused the root.
    #[error("{0}")]
    PreStore(#[from] super::pre_store::PreStoreError),
    /// Another writer holds this artifact.
    #[error("{0}")]
    Locked(#[from] super::lock::StoreLockError),
    /// A store key is not usable as a store directory name.
    #[error("store key: {0}")]
    StoreKey(#[from] super::layout::StoreKeyError),
    /// The installed tree has no record `store_path` under the VFS root
    /// the record lives in.
    #[error("record store path: {0}")]
    StorePath(#[from] super::layout::StorePathError),
    /// An install record is present, and this build refuses to read it.
    #[error("install record {}: {source}", path.display())]
    RecordParse {
        /// The record that failed to parse.
        path: PathBuf,
        /// The reason the record failed to parse.
        #[source]
        source: Box<super::record::InstallRecordParseError>,
    },
    /// The install record failed to serialise.
    #[error("install-record serialise: {0}")]
    RecordSerialise(#[from] toml::ser::Error),
    /// A filesystem operation failed.
    #[error("{op} {}: {source}", path.display())]
    Io {
        /// The operation that failed, such as "write" or "remove".
        op: &'static str,
        /// The path involved.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: std::io::Error,
    },
}

/// The map from an I/O failure of `op` on `path` to a [`StoreError::Io`].
pub(crate) fn io_err<'a>(
    op: &'static str,
    path: &'a Path,
) -> impl Fn(std::io::Error) -> StoreError + 'a {
    move |source| StoreError::Io {
        op,
        path: path.to_path_buf(),
        source,
    }
}

/// Implement `From<$source>` for an error type that wraps [`StoreError`]
/// in a `Store` variant, so `?` reaches it through the store error.
macro_rules! from_store_sources {
    ($target:ty: $($source:ty),+ $(,)?) => {
        $(
            impl From<$source> for $target {
                fn from(error: $source) -> Self {
                    Self::Store($crate::store::StoreError::from(error))
                }
            }
        )+
    };
}
pub(crate) use from_store_sources;

#[cfg(test)]
#[path = "tests/error_tests.rs"]
mod tests;
