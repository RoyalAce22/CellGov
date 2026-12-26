//! Keeps the installation that a commit replaces until the new tree is in
//! its place.

use std::path::{Path, PathBuf};

use super::core_os::write_whole;
use super::error::FirmwareInstallError;
use crate::fs_util::remove_dir_all_if_present;
use crate::store::error::io_err;
use crate::store::layout::tombstone_sibling;
use crate::store::rename::RenameRefused;
use crate::store::staging::{dir_non_empty, remove_record};

/// A replaced tree that the host did not remove, or not all of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldTreeLeft {
    /// Where the rest of the tree is.
    pub path: PathBuf,
    /// Why the host did not remove it.
    pub reason: String,
}

/// Moves a tree to an absent path, and returns the number of refusals that it
/// outwaited.
type Rename = fn(&Path, &Path) -> Result<u32, RenameRefused>;

/// The tree and the record of one entry, out of the way of a new tree.
///
/// The tree is at the tombstone path of the entry. The next install of the
/// version removes a tree that stays there. An uninstall removes it too, if
/// the version has a record.
#[derive(Debug)]
pub(super) struct SetAside<'a> {
    entry_dir: &'a Path,
    record_path: &'a Path,
    rename: Rename,
    /// Where the tree is now, if there is one.
    tree: Option<PathBuf>,
    /// Whether [`Self::take`] moved the tree from the entry. If not, the tree
    /// is where the call found it.
    moved: bool,
    /// The bytes of the record, if the entry had one.
    record: Option<Vec<u8>>,
}

impl<'a> SetAside<'a> {
    /// Removes the record at `record_path`, then moves the tree at
    /// `entry_dir` with `rename`.
    ///
    /// If no tree is at `entry_dir`, a tree at the tombstone path can be the
    /// only one on the host. It stays there until [`Self::discard`]. An empty
    /// directory at `entry_dir` is no tree, and this call removes it.
    ///
    /// # Errors
    ///
    /// After each error but [`FirmwareInstallError::RestoreFailed`], the record
    /// is as it was before the call, and so is a tree with files at the entry.
    ///
    /// - Returns [`FirmwareInstallError::ReplaceRefused`] if the host does
    ///   not move the tree, for example because a program has one of its files
    ///   open.
    /// - Returns [`FirmwareInstallError::RestoreFailed`] if the host refuses
    ///   the move and then does not write the record back.
    /// - Returns [`FirmwareInstallError::Store`] if one of these steps fails:
    ///   - the listing of the entry;
    ///   - the removal of an empty directory at the entry;
    ///   - the check for a tree at the tombstone path;
    ///   - the removal of that tree, when another one is at the entry;
    ///   - the read or the removal of the record.
    pub fn take(
        entry_dir: &'a Path,
        record_path: &'a Path,
        rename: Rename,
    ) -> Result<Self, FirmwareInstallError> {
        let tombstone = tombstone_sibling(entry_dir)
            .expect("invariant: a version key is the final component of an entry directory");
        let at_entry = dir_non_empty(entry_dir)?;
        if !at_entry {
            remove_dir_all_if_present(entry_dir).map_err(io_err("remove", entry_dir))?;
        }
        let left = std::fs::exists(&tombstone).map_err(io_err("stat", &tombstone))?;
        if at_entry && left {
            remove_dir_all_if_present(&tombstone).map_err(io_err("remove", &tombstone))?;
        }
        let record = match std::fs::read(record_path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(io_err("read", record_path)(e).into()),
        };
        // The record goes first, so a crash leaves no record that names an
        // absent tree.
        remove_record(record_path)?;
        let mut aside = Self {
            entry_dir,
            record_path,
            rename,
            tree: match (at_entry, left) {
                (true, _) => Some(entry_dir.to_path_buf()),
                (false, true) => Some(tombstone.clone()),
                (false, false) => None,
            },
            moved: false,
            record,
        };
        if at_entry {
            if let Err(source) = rename(entry_dir, &tombstone) {
                return Err(aside.put_back(FirmwareInstallError::ReplaceRefused {
                    entry_dir: entry_dir.to_path_buf(),
                    source,
                }));
            }
            aside.tree = Some(tombstone);
            aside.moved = true;
        }
        Ok(aside)
    }

    /// Whether there is a tree for [`Self::discard`] to remove.
    pub fn holds_tree(&self) -> bool {
        self.tree.is_some()
    }

    /// Puts the tree and the record back where [`Self::take`] found them.
    ///
    /// Returns `cause` for the caller. If the host refuses one of the two
    /// steps, returns [`FirmwareInstallError::RestoreFailed`].
    pub fn put_back(self, cause: FirmwareInstallError) -> FirmwareInstallError {
        let failed = |tree, source, cause| FirmwareInstallError::RestoreFailed {
            tree,
            source,
            cause: Box::new(cause),
        };
        let found_at = match self.tree {
            Some(tree) if self.moved => {
                if let Err(refused) = (self.rename)(&tree, self.entry_dir) {
                    return failed(Some(tree), refused.source, cause);
                }
                Some(self.entry_dir.to_path_buf())
            }
            tree => tree,
        };
        if let Some(record) = &self.record {
            if let Err(source) = write_whole(self.record_path, record) {
                return failed(found_at, source, cause);
            }
        }
        cause
    }

    /// Removes the tree. Returns what stays if the host does not remove all of
    /// it.
    pub fn discard(self) -> Option<OldTreeLeft> {
        let path = self.tree?;
        let refused = remove_dir_all_if_present(&path).err()?;
        let reason = refused.to_string();
        Some(OldTreeLeft { path, reason })
    }
}

#[cfg(test)]
#[path = "tests/set_aside_tests.rs"]
mod tests;
