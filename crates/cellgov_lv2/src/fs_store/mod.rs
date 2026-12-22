//! Supplies filesystem state to the LV2 `sys_fs_*` handlers.
//! [`FsStore`] holds in-memory files and open descriptors.
//! [`FsMountTable`] resolves guest paths to read-only host files.

mod error;
mod host_files;
mod mount;
mod store;

pub use error::FsError;
pub use host_files::{HostDirEntry, HostEntryKind, MountFiles, NoMountFiles};
pub use mount::{FsMount, FsMountTable};
pub use store::{DirEntry, FileStat, FsStore, SeekWhence};
