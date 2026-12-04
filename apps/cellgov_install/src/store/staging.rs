//! The staging steps the firmware and game installers share: clear a
//! staging root, discard it after a pre-commit fault, test a target
//! for content, and read or remove an install record.

use std::path::{Path, PathBuf};

use crate::fs_util::{remove_dir_all_if_present, remove_file_if_present};
use crate::progress::ProgressSink;

use super::error::{io_err, StoreError};
use super::record::{InstallRecord, RecordLoadError};

/// Clear and recreate a staging directory, so no residue from an
/// interrupted install survives into the commit rename.
///
/// Removing an interrupted multi-gigabyte tree can look like a stall.
/// An existing root therefore reports the `clearing` phase code first.
pub(crate) fn prepare_staging(
    staging_dir: &Path,
    progress: &dyn ProgressSink,
    clearing: u8,
) -> Result<(), StoreError> {
    if staging_dir.exists() {
        progress.phase(clearing);
    }
    remove_dir_all_if_present(staging_dir).map_err(io_err("remove", staging_dir))?;
    std::fs::create_dir_all(staging_dir).map_err(io_err("create dir", staging_dir))
}

/// Run `f`. If it fails, remove the staging directory.
///
/// A cleanup that cannot remove the root falsifies the discard-whole
/// invariant. `residue` then builds the caller's error from the root,
/// the cleanup failure and the original fault, so neither is dropped.
pub(crate) fn run_or_clean<T, E>(
    staging_dir: &Path,
    residue: impl FnOnce(PathBuf, std::io::Error, E) -> E,
    f: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    match f() {
        Ok(v) => Ok(v),
        Err(e) => match remove_dir_all_if_present(staging_dir) {
            Ok(_) => Err(e),
            Err(c) => Err(residue(staging_dir.to_path_buf(), c, e)),
        },
    }
}

/// Whether `path` exists and contains at least one entry.
///
/// A failed stat is an error, not an absent directory. The function
/// refuses instead of reporting an occupied target as free.
pub(crate) fn dir_non_empty(path: &Path) -> Result<bool, StoreError> {
    if !std::fs::exists(path).map_err(io_err("stat", path))? {
        return Ok(false);
    }
    let mut entries = std::fs::read_dir(path).map_err(io_err("read dir", path))?;
    Ok(entries.next().is_some())
}

/// Remove an install record. An absent record is success; every other
/// failure is named.
pub(crate) fn remove_record(record_path: &Path) -> Result<(), StoreError> {
    remove_file_if_present(record_path).map_err(io_err("remove", record_path))?;
    Ok(())
}

/// Read an install record. Return `None` when it is absent; refuse a
/// record that is there and unreadable.
pub(crate) fn read_record(path: &Path) -> Result<Option<InstallRecord>, StoreError> {
    InstallRecord::load(path).map_err(|e| match e {
        RecordLoadError::Read { path, source } => io_err("read", &path)(source),
        RecordLoadError::Parse { path, source } => StoreError::RecordParse { path, source },
    })
}
