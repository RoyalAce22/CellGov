//! Open-flag validation and the TTY-sink path allowlist.

use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::fs::{
    CELL_FS_O_ACCMODE, CELL_FS_O_APPEND, CELL_FS_O_CREAT, CELL_FS_O_EXCL, CELL_FS_O_RDWR,
    CELL_FS_O_TRUNC, CELL_FS_O_WRONLY,
};

/// Paths that accept write flags at open. A nonempty write still returns `CELL_EBADF`.
///
/// [`crate::host::Lv2Host::new`] must register each path as an empty blob so the existence check succeeds.
pub(super) const FS_TTY_SINK_PATHS: &[&str] = &["/app_home/output.txt"];

/// Checks open flags for an existing path, except for [`FS_TTY_SINK_PATHS`].
/// Exclusive creation of an existing file returns `CELL_EEXIST` ahead of `CELL_EROFS`
/// (`lv2_fs_constants`).
pub(super) fn validate_open_flags(
    flags: u32,
    path: &str,
) -> Option<cellgov_ps3_abi::lv2::errno::Lv2ErrCode> {
    if FS_TTY_SINK_PATHS.contains(&path) {
        return None;
    }
    if flags & (CELL_FS_O_CREAT | CELL_FS_O_EXCL) == CELL_FS_O_CREAT | CELL_FS_O_EXCL {
        return Some(errno::CELL_EEXIST);
    }
    let access = flags & CELL_FS_O_ACCMODE;
    if access == CELL_FS_O_WRONLY || access == CELL_FS_O_RDWR {
        return Some(errno::CELL_EROFS);
    }
    if flags & (CELL_FS_O_CREAT | CELL_FS_O_TRUNC | CELL_FS_O_APPEND) != 0 {
        return Some(errno::CELL_EROFS);
    }
    None
}

#[cfg(test)]
#[path = "tests/flags_tests.rs"]
mod tests;
