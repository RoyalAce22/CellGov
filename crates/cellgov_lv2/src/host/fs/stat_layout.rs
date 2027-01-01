//! Builds guest `CellFsStat` records and validates their output pointers.

use cellgov_diag::{Gap, System};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::ByteRange;
use cellgov_ps3_abi::lv2::fs::{
    CELL_FS_BLOCK_SIZE, CELL_FS_DISC_BLOCK_SIZE, CELL_FS_DISC_ROOT, CELL_FS_STAT_BLKSIZE_OFFSET,
    CELL_FS_STAT_SIZE, CELL_FS_STAT_SIZE_OFFSET, CELL_FS_S_IFDIR, CELL_FS_S_IFREG, CELL_FS_S_IRGRP,
    CELL_FS_S_IROTH, CELL_FS_S_IRUSR, CELL_FS_S_IXGRP, CELL_FS_S_IXOTH, CELL_FS_S_IXUSR,
};

use crate::host::Lv2Runtime;

use super::ptr::out_ptr_writable;

/// The part that each [`cell_fs_stat_write`] record lacks.
///
/// Facts: `lv2.fs.flash_root_mode`, `lv2.fs.flash_file_mode`, `lv2.fs.flash_directory_sizes`.
pub(super) const FILE_ATTRIBUTES: Gap =
    Gap::not_modelled(System::Lv2, "the times, the owner and the mode of a file");

/// Mode that CellGov reports for a regular read-only file.
///
/// Facts: `lv2.fs.created_file_permissions`.
pub(super) const CELL_FS_S_IFREG_R_ONLY_MODE: u32 =
    CELL_FS_S_IFREG | CELL_FS_S_IRUSR | CELL_FS_S_IRGRP | CELL_FS_S_IROTH;

/// Mode that CellGov reports for a mounted directory.
pub(super) const CELL_FS_S_IFDIR_R_ONLY_MODE: u32 = CELL_FS_S_IFDIR
    | CELL_FS_S_IRUSR
    | CELL_FS_S_IXUSR
    | CELL_FS_S_IRGRP
    | CELL_FS_S_IXGRP
    | CELL_FS_S_IROTH
    | CELL_FS_S_IXOTH;

/// Reports the disc block size for paths under `CELL_FS_DISC_ROOT`, and 512 bytes for every other path.
/// A retail console gives a program no `/app_home`, so 512 there is CellGov's choice.
///
/// Facts: `lv2.fs.retail_app_home`.
pub(super) fn block_size_of(path: &str) -> u64 {
    let on_disc = path
        .strip_prefix(CELL_FS_DISC_ROOT)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    if on_disc {
        CELL_FS_DISC_BLOCK_SIZE
    } else {
        CELL_FS_BLOCK_SIZE
    }
}

/// Checks that a nonzero, 4-byte-aligned guest address starts a writable range for the full packed `CellFsStat`.
pub(super) fn is_stat_ptr_writable(rt: &dyn Lv2Runtime, stat_out_ptr: u32) -> bool {
    out_ptr_writable(rt, stat_out_ptr, CELL_FS_STAT_SIZE as usize, 4)
}

/// Builds a write effect for the 52-byte big-endian `CellFsStat` record.
/// The record uses zero for all timestamps so host time cannot affect it.
pub(super) fn cell_fs_stat_write(
    mode: u32,
    size: u64,
    blksize: u64,
    stat_out_ptr: u32,
    source: UnitId,
    source_time: cellgov_time::GuestTicks,
) -> Effect {
    let mut blob = [0u8; CELL_FS_STAT_SIZE as usize];
    blob[0..4].copy_from_slice(&mode.to_be_bytes());
    // The record uses zero for both `uid` and `gid`.
    blob[CELL_FS_STAT_SIZE_OFFSET..CELL_FS_STAT_SIZE_OFFSET + 8]
        .copy_from_slice(&size.to_be_bytes());
    blob[CELL_FS_STAT_BLKSIZE_OFFSET..CELL_FS_STAT_BLKSIZE_OFFSET + 8]
        .copy_from_slice(&blksize.to_be_bytes());
    Effect::shared_write(
        ByteRange::contiguous_u32(stat_out_ptr, CELL_FS_STAT_SIZE as u32),
        WritePayload::from_slice(&blob),
        source,
        source_time,
    )
}
