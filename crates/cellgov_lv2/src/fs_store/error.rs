//! Error types for the filesystem store.

/// Filesystem errors that LV2 dispatch maps to guest error codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FsError {
    /// The file descriptor does not identify an open file.
    #[error("unknown file descriptor")]
    UnknownFd,
    /// The directory descriptor does not identify an open directory.
    #[error("unknown directory descriptor")]
    UnknownDir,
    /// Path is not registered in the blob table.
    #[error("unknown path")]
    UnknownPath,
    /// Seek offset would land outside `[0, u64::MAX]`.
    #[error("seek offset out of range")]
    SeekOutOfRange,
    /// The allocator has no free file descriptors.
    #[error("fd allocator exhausted")]
    FdExhausted,
    /// The path already has an immutable blob.
    #[error("path already registered")]
    PathAlreadyRegistered,
    /// The guest path prefix already has a mount.
    #[error("mount prefix already registered")]
    MountAlreadyRegistered,
    /// LV2 dispatch returns `CELL_EACCES` for path traversal.
    #[error("path traversal rejected")]
    PathTraversal,
}
