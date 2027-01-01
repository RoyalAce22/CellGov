//! Guest-path scanning and disambiguation.

use cellgov_diag::{Gap, System};
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::fs::{
    CELL_FS_MAX_FS_FILE_NAME_LENGTH, CELL_FS_MAX_PATH_LENGTH, GAME_PROCESS_MOUNTED_ROOTS,
};

use crate::host::Lv2Runtime;

/// The part that a refusal of a path that is not UTF-8 lacks. No capture gives such a path.
pub(super) const PATH_TEXT: Gap = Gap::not_modelled(System::Lv2, "a path that is not UTF-8");

/// Maximum number of bytes to scan, including the NUL terminator of the longest path that `lv2_fs_path_limit` probes.
const PATH_SCAN_LIMIT: usize = 4097;

/// Reads a NUL-terminated guest path without requiring UTF-8.
/// The device component does not count toward [`CELL_FS_MAX_PATH_LENGTH`].
///
/// The initial scan uses one read. A failed scan needs up to two additional reads.
///
/// # Errors
///
/// - `CELL_EFAULT` if the scan reaches unmapped memory. If the path exceeds a length limit before
///   that point, the console's answer is unprobed.
/// - `CELL_ENAMETOOLONG` if the scan reaches [`PATH_SCAN_LIMIT`] without a NUL.
/// - `CELL_ENAMETOOLONG` if the path exceeds [`CELL_FS_MAX_PATH_LENGTH`] or one name exceeds [`CELL_FS_MAX_FS_FILE_NAME_LENGTH`].
///
/// Facts: `lv2.fs.path_limit_hdd`, `lv2.fs.path_limit_flash`, `lv2.fs.path_limit_probe`, `lv2.fs.name_limit`.
pub(super) fn read_path_bytes(
    rt: &dyn Lv2Runtime,
    path_ptr: u32,
) -> Result<Vec<u8>, cellgov_ps3_abi::lv2::errno::Lv2ErrCode> {
    let addr = u64::from(path_ptr);
    let Some(path) = rt.read_committed_until(addr, PATH_SCAN_LIMIT, 0) else {
        // Distinguish a fully mapped window without a NUL from a scan that reaches unmapped memory.
        if rt.read_committed(addr, 1).is_none() {
            return Err(errno::CELL_EFAULT);
        }
        if rt.read_committed(addr, PATH_SCAN_LIMIT).is_some() {
            return Err(errno::CELL_ENAMETOOLONG);
        }
        return Err(errno::CELL_EFAULT);
    };
    let below_device = path.len() - device_len(&path);
    let long_name = path
        .split(|&b| b == b'/')
        .any(|name| name.len() > usize::from(CELL_FS_MAX_FS_FILE_NAME_LENGTH));
    if below_device > CELL_FS_MAX_PATH_LENGTH || long_name {
        return Err(errno::CELL_ENAMETOOLONG);
    }
    Ok(path.to_vec())
}

/// Maps paths outside the mount table to guest errors.
///
/// - `/` returns `CELL_ENOENT`.
/// - A relative path returns `CELL_ENOENT`.
/// - A known game-process mount root returns `CELL_ENOENT`.
/// - Other roots return `CELL_ENOTMOUNTED`.
///
/// Facts: `lv2.fs.root_open`, `lv2.fs.root_opendir`.
pub(super) fn unmounted_answer(path: &str) -> cellgov_ps3_abi::lv2::errno::Lv2ErrCode {
    let root = &path.as_bytes()[..device_len(path.as_bytes())];
    if root.len() <= 1
        || GAME_PROCESS_MOUNTED_ROOTS
            .iter()
            .any(|r| r.as_bytes() == root)
    {
        errno::CELL_ENOENT
    } else {
        errno::CELL_ENOTMOUNTED
    }
}

/// Returns the byte length of the first component, including its leading slash.
/// For a relative path, returns zero.
fn device_len(path: &[u8]) -> usize {
    match path.split_first() {
        Some((b'/', rest)) => 1 + rest.iter().position(|&b| b == b'/').unwrap_or(rest.len()),
        _ => 0,
    }
}

#[cfg(test)]
#[path = "tests/path_tests.rs"]
mod tests;
