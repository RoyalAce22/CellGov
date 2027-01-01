//! Open-flag validation and the TTY-sink path allowlist.

use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::fs::{
    CELL_FS_DISC_ROOT, CELL_FS_O_ACCMODE, CELL_FS_O_APPEND, CELL_FS_O_CREAT, CELL_FS_O_EXCL,
    CELL_FS_O_RDWR, CELL_FS_O_TRUNC, CELL_FS_O_WRONLY,
};

/// Paths that accept write flags at open.
/// If a guest writes a nonempty payload, `sys_fs_write` returns `CELL_EBADF`.
///
/// [`crate::host::Lv2Host::new`] must register each path as an empty blob so the existence check succeeds.
pub(super) const FS_TTY_SINK_PATHS: &[&str] = &["/app_home/output.txt"];

/// Returns `None` for paths in [`FS_TTY_SINK_PATHS`].
/// For other existing paths, validates the open flags.
/// For an existing file, `O_CREAT | O_EXCL` returns `CELL_EEXIST` before the read-only check (`lv2_fs_constants`).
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

/// Whether CellGov refuses `flags` for `path` only because its mounts are read-only.
///
/// The flash and the disc are read-only for a game on the console too.
pub(super) fn needs_writable_mount(flags: u32, path: &str) -> bool {
    let read_only = path.starts_with("/dev_flash") || path.starts_with(CELL_FS_DISC_ROOT);
    let writes = CELL_FS_O_ACCMODE | CELL_FS_O_CREAT | CELL_FS_O_TRUNC | CELL_FS_O_APPEND;
    !read_only && flags & writes != 0
}

#[cfg(test)]
#[path = "tests/flags_tests.rs"]
mod tests;
