//! Mount-table resolution with single-read disk caching.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use cellgov_ps3_abi::lv2::errno;

use crate::fs_store::{DirEntry, FsError, HostEntryKind, MountFiles};
use crate::host::Lv2Host;

/// Outcome of a host-side mount-table lookup for a regular-file path.
pub(super) enum MountResolution {
    /// No mount prefix matched.
    Unmounted,
    /// The file store now holds the host bytes under the original guest path. The caller can retry the store lookup.
    Cached,
    /// Mount matched but the host-side lookup failed.
    Failed(cellgov_ps3_abi::lv2::errno::Lv2ErrCode),
}

/// Result of a directory lookup. Each `sys_fs_opendir` requests a fresh snapshot.
pub(super) enum DirMountResolution {
    Unmounted,
    /// Entries in UTF-8 byte order. See [`Lv2Host::try_mount_resolve_dir`] for merge rules.
    Snapshot(Vec<DirEntry>),
    Failed(cellgov_ps3_abi::lv2::errno::Lv2ErrCode),
}

impl Lv2Host {
    /// Caches a mounted file under its guest path.
    /// A successful lookup reads the host file once. Later opens use the immutable cached bytes.
    pub(super) fn try_mount_resolve_and_cache(&mut self, path: &str) -> MountResolution {
        let candidates = match resolve_candidates(self, path) {
            Ok(c) => c,
            Err(MountResolveErr::Unmounted) => return MountResolution::Unmounted,
            Err(MountResolveErr::Failed(code)) => return MountResolution::Failed(code),
        };

        let files = self.fs_mounts().files();
        let host_path = match first_existing(files, &candidates) {
            Ok(Some((host_path, HostEntryKind::File))) => host_path.to_path_buf(),
            // An earlier directory hides a file under the same name in a later root.
            Ok(Some(_)) | Ok(None) => return MountResolution::Failed(errno::CELL_ENOENT),
            Err((candidate, kind)) => {
                let code = self.mount_candidate_unreadable(path, candidate, kind);
                return MountResolution::Failed(code);
            }
        };

        let bytes = match files.read(&host_path) {
            Ok(b) => b,
            // A read failure on this root stops the lookup just like a failed metadata probe.
            Err(kind) => {
                let code = self.mount_candidate_unreadable(path, &host_path, kind);
                return MountResolution::Failed(code);
            }
        };

        match self.fs_store_mut().register_blob(path.to_string(), bytes) {
            Ok(()) => MountResolution::Cached,
            Err(FsError::PathAlreadyRegistered) => {
                self.record_invariant_break(
                    "dispatch.fs.mount_register_double",
                    format_args!(
                        "register_blob returned PathAlreadyRegistered for {path:?} \
                         after UnknownPath; contract violated"
                    ),
                );
                MountResolution::Failed(errno::CELL_EFAULT)
            }
            Err(other) => {
                self.record_invariant_break(
                    "dispatch.fs.mount_register_unexpected",
                    format_args!(
                        "register_blob returned {other:?} for {path:?}; contract violated"
                    ),
                );
                MountResolution::Failed(errno::CELL_EFAULT)
            }
        }
    }

    /// Tests whether the earliest matching root holds a directory.
    /// If a root is unreadable, the file lookup that follows reports the error.
    pub(super) fn mount_holds_directory(&mut self, path: &str) -> bool {
        let Ok(candidates) = resolve_candidates(self, path) else {
            return false;
        };
        matches!(
            first_existing(self.fs_mounts().files(), &candidates),
            Ok(Some((_, HostEntryKind::Directory)))
        )
    }

    /// Takes a directory snapshot across the mount roots.
    ///
    /// - The earliest root with the directory name determines whether it names a directory.
    /// - The earliest contributing root with an entry name supplies that entry.
    /// - The listing uses UTF-8 byte order.
    /// - The listing omits symbolic links, special files, and names that are invalid UTF-8.
    /// - An unreadable root fails the lookup.
    pub(super) fn try_mount_resolve_dir(&mut self, path: &str) -> DirMountResolution {
        let candidates = match resolve_candidates(self, path) {
            Ok(c) => c,
            Err(MountResolveErr::Unmounted) => return DirMountResolution::Unmounted,
            Err(MountResolveErr::Failed(code)) => return DirMountResolution::Failed(code),
        };

        // Use the same metadata probe to decide the type and identify which roots supply entries.
        let files = self.fs_mounts().files();
        let mut present: Vec<(&Path, HostEntryKind)> = Vec::new();
        for candidate in &candidates {
            match probe(files, candidate) {
                Ok(kind) => {
                    if present.is_empty() && kind != HostEntryKind::Directory {
                        return DirMountResolution::Failed(errno::CELL_ENOTDIR);
                    }
                    present.push((candidate.as_path(), kind));
                }
                Err(CandidateMiss::Absent) => {}
                Err(CandidateMiss::Unreadable(kind)) => {
                    let code = self.mount_candidate_unreadable(path, candidate, kind);
                    return DirMountResolution::Failed(code);
                }
            }
        }
        if present.is_empty() {
            return DirMountResolution::Failed(errno::CELL_ENOENT);
        }

        let mut merged: BTreeMap<String, DirEntry> = BTreeMap::new();
        for (candidate, kind) in &present {
            if *kind != HostEntryKind::Directory {
                continue;
            }
            if let Err(kind) = collect_dir_entries(files, candidate, &mut merged) {
                let code = self.mount_candidate_unreadable(path, candidate, kind);
                return DirMountResolution::Failed(code);
            }
        }
        DirMountResolution::Snapshot(merged.into_values().collect())
    }

    fn mount_candidate_unreadable(
        &mut self,
        path: &str,
        candidate: &Path,
        kind: ErrorKind,
    ) -> cellgov_ps3_abi::lv2::errno::Lv2ErrCode {
        self.log_invariant_break(
            "dispatch.fs.mount_candidate_unreadable",
            format_args!(
                "host lookup of {candidate:?} while resolving {path:?} failed with \
                 {kind:?}; refusing to fall through to a later root"
            ),
        );
        if kind == ErrorKind::PermissionDenied {
            errno::CELL_EACCES
        } else {
            errno::CELL_EIO
        }
    }
}

/// Adds directory entries and keeps any entry already present under the same name.
///
/// # Errors
///
/// Returns the host error kind if directory enumeration fails. The caller maps it to a guest error.
fn collect_dir_entries(
    files: &dyn MountFiles,
    host_path: &Path,
    merged: &mut BTreeMap<String, DirEntry>,
) -> Result<(), ErrorKind> {
    for entry in files.list(host_path)? {
        let is_directory = match entry.kind {
            HostEntryKind::Directory => true,
            HostEntryKind::File => false,
            HostEntryKind::Other => continue,
        };
        let name = match entry.name.into_string() {
            Ok(s) => s,
            Err(_) => continue,
        };
        merged
            .entry(name.clone())
            .or_insert(DirEntry { name, is_directory });
    }
    Ok(())
}

/// Why a probed root does not answer for a guest path.
enum CandidateMiss {
    /// The name is not under this root.
    Absent,
    /// The host would not say what this root holds.
    Unreadable(ErrorKind),
}

/// Distinguishes an absent path from an unreadable mount root.
///
/// The following errors all permit a lookup in the next root:
///
/// - `NotFound`.
/// - `NotADirectory`, when a path component is a regular file.
/// - `InvalidFilename`, when the host cannot represent the name.
fn probe(files: &dyn MountFiles, candidate: &Path) -> Result<HostEntryKind, CandidateMiss> {
    match files.kind(candidate) {
        Ok(kind) => Ok(kind),
        Err(ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::InvalidFilename) => {
            Err(CandidateMiss::Absent)
        }
        Err(kind) => Err(CandidateMiss::Unreadable(kind)),
    }
}

/// Finds the first existing candidate in mount order.
///
/// # Errors
///
/// Returns the first unreadable candidate and its host error kind.
fn first_existing<'c>(
    files: &dyn MountFiles,
    candidates: &'c [PathBuf],
) -> Result<Option<(&'c Path, HostEntryKind)>, (&'c Path, ErrorKind)> {
    for candidate in candidates {
        match probe(files, candidate) {
            Ok(kind) => return Ok(Some((candidate.as_path(), kind))),
            Err(CandidateMiss::Absent) => {}
            Err(CandidateMiss::Unreadable(kind)) => return Err((candidate.as_path(), kind)),
        }
    }
    Ok(None)
}

#[derive(Debug, thiserror::Error)]
enum MountResolveErr {
    #[error("no mount matched")]
    Unmounted,
    #[error("mount resolve failed: lv2 errno 0x{:08x}", .0.code)]
    Failed(cellgov_ps3_abi::lv2::errno::Lv2ErrCode),
}

fn resolve_candidates(host: &mut Lv2Host, path: &str) -> Result<Vec<PathBuf>, MountResolveErr> {
    match host.fs_mounts().resolve_candidates(path) {
        Ok(Some(c)) => Ok(c),
        Ok(None) => Err(MountResolveErr::Unmounted),
        Err(FsError::PathTraversal) => Err(MountResolveErr::Failed(errno::CELL_EACCES)),
        Err(other) => {
            host.record_invariant_break(
                "dispatch.fs.mount_resolve_unexpected",
                format_args!(
                    "FsMountTable::resolve_candidates returned {other:?} for {path:?}; \
                     contract violated"
                ),
            );
            Err(MountResolveErr::Failed(errno::CELL_EFAULT))
        }
    }
}

#[cfg(test)]
#[path = "tests/overlay_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/mount_files_tests.rs"]
mod files_tests;
