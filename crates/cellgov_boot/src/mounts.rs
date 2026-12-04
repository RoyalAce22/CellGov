//! Boot-time mount-table provider.
//!
//! Reads each `[[fs.mounts]]` entry, resolves the host directory
//! (with optional per-mount env-var override), and adds an
//! [`FsMount`] to [`Lv2Host::fs_mounts_mut`]. A missing or
//! non-directory host root is a startup error. `HostMountFiles` is the
//! host file system the mount table reads through.
//!
//! # Validation order
//!
//! Per-entry: pure-shape validation (prefix and host string) runs
//! before any I/O or env lookup, so a multi-error manifest surfaces
//! shape problems before I/O problems.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use cellgov_lv2::{FsMount, HostDirEntry, HostEntryKind, Lv2Host, MountFiles};

use super::host_path::resolve_host_path;
use super::manifest::MountEntry;

/// The host file system, as a boot supplies it to the LV2 mount table.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct HostMountFiles;

fn host_kind(file_type: std::fs::FileType) -> HostEntryKind {
    if file_type.is_dir() {
        HostEntryKind::Directory
    } else if file_type.is_file() {
        HostEntryKind::File
    } else {
        HostEntryKind::Other
    }
}

impl MountFiles for HostMountFiles {
    fn kind(&self, path: &Path) -> Result<HostEntryKind, ErrorKind> {
        let md = std::fs::metadata(path).map_err(|e| e.kind())?;
        Ok(host_kind(md.file_type()))
    }

    fn read(&self, path: &Path) -> Result<Vec<u8>, ErrorKind> {
        std::fs::read(path).map_err(|e| e.kind())
    }

    fn list(&self, path: &Path) -> Result<Vec<HostDirEntry>, ErrorKind> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(path).map_err(|e| e.kind())? {
            let entry = entry.map_err(|e| e.kind())?;
            let kind = host_kind(entry.file_type().map_err(|e| e.kind())?);
            out.push(HostDirEntry {
                name: entry.file_name(),
                kind,
            });
        }
        Ok(out)
    }
}

/// One composed mount: a guest prefix and the host roots that answer
/// it, in probe order.
///
/// [`crate::prepare`] registers these before the manifest's own mounts,
/// so a manifest prefix that encloses a composed one cannot answer
/// first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedMount {
    /// Guest path prefix.
    pub prefix: String,
    /// Host roots, first hit wins.
    pub roots: Vec<PathBuf>,
}

/// Why `register_mounts` could not register a mount entry.
#[derive(Debug, thiserror::Error)]
pub enum MountRegisterError {
    /// Prefix failed shape validation (empty, non-`/`, `..` segment).
    #[error("mounts: prefix {prefix:?} is invalid: {reason}")]
    InvalidPrefix {
        /// The guest prefix the entry declares.
        prefix: String,
        /// Which shape rule it broke.
        reason: String,
    },
    /// Host string failed shape validation (empty, `..` segment,
    /// non-POSIX shape, a shape Windows reads differently, or empty
    /// `override_env` name).
    #[error("mounts: host {host:?} for prefix {prefix:?} is invalid: {reason}")]
    InvalidHost {
        /// The guest prefix the entry declares.
        prefix: String,
        /// The host string the entry declares.
        host: String,
        /// Which shape rule it broke.
        reason: String,
    },
    /// Host root does not exist.
    #[error(
        "mounts: prefix {:?} resolved to {} which does not exist{}",
        prefix,
        host_path.display(),
        render_override_hint(override_env)
    )]
    HostRootMissing {
        /// The guest prefix the entry declares.
        prefix: String,
        /// The host directory the entry resolved to.
        host_path: PathBuf,
        /// Override env var name, surfaced in Display.
        override_env: Option<String>,
    },
    /// Host root exists but is not a directory.
    #[error(
        "mounts: prefix {:?} resolved to {} which exists but is not a directory{}",
        prefix,
        host_path.display(),
        render_override_hint(override_env)
    )]
    HostRootNotDirectory {
        /// The guest prefix the entry declares.
        prefix: String,
        /// The host path the entry resolved to.
        host_path: PathBuf,
        /// Override env var name, surfaced in Display.
        override_env: Option<String>,
    },
    /// Host-root metadata probe failed (non-NotFound I/O error).
    #[error(
        "mounts: prefix {:?} could not stat {}: {source}{}",
        prefix,
        host_path.display(),
        render_override_hint(override_env)
    )]
    HostRootIo {
        /// The guest prefix the entry declares.
        prefix: String,
        /// The host path the probe was refused on.
        host_path: PathBuf,
        /// What the probe refused with.
        #[source]
        source: std::io::Error,
        /// Override env var name, surfaced in Display.
        override_env: Option<String>,
    },
    /// `FsMountTable::add` rejected the prefix.
    #[error("mounts: prefix {prefix:?} is already registered (FsMountTable rejected it)")]
    DuplicatePrefix {
        /// The guest prefix already answered by another mount.
        prefix: String,
    },
    /// The entry declares no `host`, its override env var is unset,
    /// and the composition names no EBOOT directory to default to.
    #[error(
        "mounts: prefix {prefix:?} declares no host, {} and the composition names no EBOOT \
         directory to default to",
        render_no_override(override_env)
    )]
    NoHost {
        /// The guest prefix the entry declares.
        prefix: String,
        /// The override env var the entry declares, if any.
        override_env: Option<String>,
    },
}

fn render_override_hint(override_env: &Option<String>) -> String {
    match override_env {
        Some(env) => format!(
            " (override env var {env} is set; either point it at a real directory or \
             unset {env} to mount the composition's EBOOT directories)"
        ),
        None => String::new(),
    }
}

fn render_no_override(override_env: &Option<String>) -> String {
    match override_env {
        Some(env) => format!("{env} is unset"),
        None => "it names no override_env".to_string(),
    }
}

/// Canonicalize an already-verified directory so symlink-divergent
/// checkouts produce the same `host_root` (byte-identical replay).
fn canonicalize_existing(
    prefix: &str,
    host_path: &Path,
    override_env: &Option<String>,
) -> Result<PathBuf, MountRegisterError> {
    std::fs::canonicalize(host_path).map_err(|source| MountRegisterError::HostRootIo {
        prefix: prefix.to_string(),
        host_path: host_path.to_path_buf(),
        source,
        override_env: override_env.clone(),
    })
}

/// Pure-shape prefix validation. Runs before any I/O or env lookup.
fn validate_prefix(prefix: &str) -> Result<(), MountRegisterError> {
    if prefix.is_empty() {
        return Err(MountRegisterError::InvalidPrefix {
            prefix: prefix.to_string(),
            reason: "prefix is empty".to_string(),
        });
    }
    if !prefix.starts_with('/') {
        return Err(MountRegisterError::InvalidPrefix {
            prefix: prefix.to_string(),
            reason: "prefix must start with '/'".to_string(),
        });
    }
    if prefix.split('/').any(|seg| seg == "..") {
        return Err(MountRegisterError::InvalidPrefix {
            prefix: prefix.to_string(),
            reason: "prefix must not contain '..' segments".to_string(),
        });
    }
    Ok(())
}

/// Pure-shape host-string validation. Runs before any I/O.
///
/// Rejects:
///
/// - an empty string;
/// - any `\`;
/// - any `..` segment;
/// - a drive-letter shape (`C:x`, `C:/foo`);
/// - a shape that Windows reads as another file or a device
///   ([`windows_reads_differently`]).
fn validate_host_shape(prefix: &str, host: &str) -> Result<(), MountRegisterError> {
    if host.is_empty() {
        return Err(MountRegisterError::InvalidHost {
            prefix: prefix.to_string(),
            host: host.to_string(),
            reason: "host string is empty".to_string(),
        });
    }
    // Backslash rejection must precede components(): a string like
    // `foo\..\bar` parses as one Normal segment on POSIX but as
    // `[Normal, ParentDir, Normal]` on Windows, so the dotdot
    // detector would differ across platforms.
    if host.contains('\\') {
        return Err(MountRegisterError::InvalidHost {
            prefix: prefix.to_string(),
            host: host.to_string(),
            reason: "host must not contain '\\' (backslash); use POSIX-shape \
                     forward slashes only"
                .to_string(),
        });
    }
    if Path::new(host)
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(MountRegisterError::InvalidHost {
            prefix: prefix.to_string(),
            host: host.to_string(),
            reason: "host must not contain '..' segments".to_string(),
        });
    }
    if !host.starts_with('/') && looks_non_posix_absolute(host) {
        return Err(MountRegisterError::InvalidHost {
            prefix: prefix.to_string(),
            host: host.to_string(),
            reason: "host must use POSIX shape; rewrite with forward slashes \
                     and a leading '/' for an absolute path"
                .to_string(),
        });
    }
    if let Some(reason) = windows_reads_differently(host) {
        return Err(MountRegisterError::InvalidHost {
            prefix: prefix.to_string(),
            host: host.to_string(),
            reason: reason.to_string(),
        });
    }
    Ok(())
}

/// Return the rule that `host` breaks when Windows path normalization
/// reads it as a different file or a device, else `None`.
///
/// Windows turns `/` into `\` before it reads a path. The rules:
///
/// - A leading `//` names a UNC share or a device namespace.
/// - A `:` names a drive or an NTFS alternate data stream.
/// - A segment that ends in `.` or a space loses that tail.
/// - A reserved device name names a device, with or without an
///   extension.
fn windows_reads_differently(host: &str) -> Option<&'static str> {
    if host.starts_with("//") {
        return Some(
            "host must not start with '//'; Windows reads it as a UNC share \
             or a device path",
        );
    }
    if host.contains(':') {
        return Some(
            "host must not contain ':'; Windows reads it as a drive or an \
             NTFS stream name",
        );
    }
    let segments = host.split('/').filter(|seg| !seg.is_empty() && *seg != ".");
    for seg in segments {
        if seg.ends_with(['.', ' ']) {
            return Some(
                "host segments must not end in '.' or ' '; Windows drops \
                 that tail",
            );
        }
        if is_windows_device_name(seg) {
            return Some(
                "host must not name a Windows device (CON, PRN, AUX, NUL, \
                 CONIN$, CONOUT$, or a COM or LPT port) in any segment",
            );
        }
    }
    None
}

/// The DOS device names that Windows reserves in every directory.
const WINDOWS_DEVICE_NAMES: &[&str] = &[
    "CON",
    "PRN",
    "AUX",
    "NUL",
    "CONIN$",
    "CONOUT$",
    "COM0",
    "COM1",
    "COM2",
    "COM3",
    "COM4",
    "COM5",
    "COM6",
    "COM7",
    "COM8",
    "COM9",
    "COM\u{b9}",
    "COM\u{b2}",
    "COM\u{b3}",
    "LPT0",
    "LPT1",
    "LPT2",
    "LPT3",
    "LPT4",
    "LPT5",
    "LPT6",
    "LPT7",
    "LPT8",
    "LPT9",
    "LPT\u{b9}",
    "LPT\u{b2}",
    "LPT\u{b3}",
];

/// True when `segment` names a reserved Windows device.
///
/// Windows compares the part before the first `.`, without its
/// trailing spaces, and ignores case, so `nul.txt` and `Con ` are
/// devices too.
fn is_windows_device_name(segment: &str) -> bool {
    let stem = segment
        .split('.')
        .next()
        .unwrap_or(segment)
        .trim_end_matches(' ');
    WINDOWS_DEVICE_NAMES
        .iter()
        .any(|name| stem.eq_ignore_ascii_case(name))
}

/// Detect non-POSIX absolute path shapes (UNC, backslash root,
/// drive letter) that `resolve_host_path` would otherwise treat as
/// relative.
fn looks_non_posix_absolute(host: &str) -> bool {
    if host.starts_with('\\') {
        return true;
    }
    // Drive-letter form: alpha + `:` at offsets 0..=1.
    let bytes = host.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return true;
    }
    false
}

/// Reject `override_env = Some("")`.
fn validate_override_env_name(
    prefix: &str,
    env_name: Option<&str>,
) -> Result<(), MountRegisterError> {
    let Some(name) = env_name else {
        return Ok(());
    };
    if name.is_empty() {
        return Err(MountRegisterError::InvalidHost {
            prefix: prefix.to_string(),
            host: String::new(),
            reason: "override_env name is empty; either remove the field \
                     or set it to a real env-var name"
                .to_string(),
        });
    }
    Ok(())
}

/// Return the rule of [`validate_host_shape`] that `host` breaks, or
/// `None` when `host` keeps every rule.
pub(crate) fn host_shape_refusal(host: &str) -> Option<String> {
    match validate_host_shape("", host) {
        Ok(()) => None,
        Err(MountRegisterError::InvalidHost { reason, .. }) => Some(reason),
        Err(other) => Some(other.to_string()),
    }
}

/// Returns the env value when set non-empty after trimming; `None`
/// otherwise. Whitespace-only is treated as unset to avoid mounting
/// `workspace_root.join(" ")`.
fn override_host_from_env<F>(entry: &MountEntry, mut getter: F) -> Option<String>
where
    F: FnMut(&str) -> Option<String>,
{
    let env_name = entry.override_env.as_deref()?;
    let value = getter(env_name)?;
    if value.trim().is_empty() {
        None
    } else {
        Some(value)
    }
}

/// Probe `host_path` and return a typed error per failure shape.
fn check_host_root_is_dir(
    host_path: &Path,
    prefix: &str,
    override_env: &Option<String>,
) -> Result<(), MountRegisterError> {
    match std::fs::metadata(host_path) {
        Ok(md) if md.is_dir() => Ok(()),
        Ok(_) => Err(MountRegisterError::HostRootNotDirectory {
            prefix: prefix.to_string(),
            host_path: host_path.to_path_buf(),
            override_env: override_env.clone(),
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(MountRegisterError::HostRootMissing {
                prefix: prefix.to_string(),
                host_path: host_path.to_path_buf(),
                override_env: override_env.clone(),
            })
        }
        Err(e) => Err(MountRegisterError::HostRootIo {
            prefix: prefix.to_string(),
            host_path: host_path.to_path_buf(),
            source: e,
            override_env: override_env.clone(),
        }),
    }
}

/// Register each manifest mount in `host.fs_mounts_mut()`.
///
/// The host directory of an entry is the first of:
///
/// 1. the value of `override_env`, when `getter` returns it non-empty;
/// 2. the manifest's `host`;
/// 3. `usrdir_bases`, the EBOOT directories in probe order (a
///    selected update's first). Every one becomes a root of the
///    mount, so an earlier one shadows a later one, as the composed
///    game mount layers them.
///
/// A relative string from the first two resolves against
/// `workspace_root`. Each of `usrdir_bases` resolves as given; an
/// empty path counts as absent.
///
/// # Per-entry validation order
///
/// 1. Prefix shape.
/// 2. `override_env` name shape.
/// 3. Manifest `host` shape, if the entry declares one.
/// 4. Host directory choice; a chosen env value also passes the
///    `host` shape check.
/// 5. Host directory probe, of every root.
/// 6. `std::fs::canonicalize`, of every root.
/// 7. `FsMount::with_roots`, then in-slice and cross-call duplicate
///    check using the normalized prefix.
///
/// # Atomicity
///
/// All entries are validated and built into `FsMount` values before
/// any mutation of `host`. On any failure the mount table is untouched.
///
/// # Errors
///
/// [`MountRegisterError::NoHost`] when none of the three choices
/// yields a directory.
pub fn register_mounts<F>(
    mounts: &[MountEntry],
    workspace_root: &Path,
    usrdir_bases: &[PathBuf],
    mut getter: F,
    host: &mut Lv2Host,
) -> Result<usize, MountRegisterError>
where
    F: FnMut(&str) -> Option<String>,
{
    use std::collections::BTreeSet;

    // Snapshot existing prefixes so cross-call duplicates surface in
    // the validation phase.
    let existing_prefixes: BTreeSet<String> = host
        .fs_mounts()
        .mounts()
        .map(|m| m.prefix.clone())
        .collect();
    let mut seen_in_slice: BTreeSet<String> = BTreeSet::new();
    let mut prepared: Vec<FsMount> = Vec::with_capacity(mounts.len());
    // `Path::parent` of a bare filename is `Some("")`, which names no
    // directory.
    let usrdir_bases: Vec<&Path> = usrdir_bases
        .iter()
        .map(PathBuf::as_path)
        .filter(|p| !p.as_os_str().is_empty())
        .collect();

    for entry in mounts {
        validate_prefix(&entry.prefix)?;
        validate_override_env_name(&entry.prefix, entry.override_env.as_deref())?;
        if let Some(declared) = &entry.host {
            validate_host_shape(&entry.prefix, declared)?;
        }

        let (host_paths, override_env_for_err) = match override_host_from_env(entry, &mut getter) {
            Some(v) => {
                // Re-validate the env value: it obeys the same shape
                // rules as the committed manifest path.
                validate_host_shape(&entry.prefix, &v)?;
                (
                    vec![resolve_host_path(workspace_root, &v)],
                    entry.override_env.clone(),
                )
            }
            None => match (&entry.host, usrdir_bases.is_empty()) {
                (Some(declared), _) => (vec![resolve_host_path(workspace_root, declared)], None),
                (None, false) => (usrdir_bases.iter().map(|p| p.to_path_buf()).collect(), None),
                (None, true) => {
                    return Err(MountRegisterError::NoHost {
                        prefix: entry.prefix.clone(),
                        override_env: entry.override_env.clone(),
                    });
                }
            },
        };
        let mut roots = Vec::with_capacity(host_paths.len());
        for host_path in &host_paths {
            check_host_root_is_dir(host_path, &entry.prefix, &override_env_for_err)?;
            roots.push(canonicalize_existing(
                &entry.prefix,
                host_path,
                &override_env_for_err,
            )?);
        }

        // validate_prefix passed the prefix and the root list is
        // non-empty, so FsMount::with_roots succeeds. A None means
        // validate_prefix and the mount diverged; report InvalidPrefix
        // instead of a panic.
        let mount = FsMount::with_roots(entry.prefix.clone(), roots).ok_or_else(|| {
            MountRegisterError::InvalidPrefix {
                prefix: entry.prefix.clone(),
                reason: "FsMount::with_roots rejected a prefix that passed validate_prefix; \
                         contract drift between the two validators"
                    .to_string(),
            }
        })?;

        // Use the FsMount-normalized prefix (no trailing slash) for
        // dedup so `/app_home` and `/app_home/` collide.
        let normalized = mount.prefix.clone();
        if existing_prefixes.contains(&normalized) || !seen_in_slice.insert(normalized.clone()) {
            return Err(MountRegisterError::DuplicatePrefix { prefix: normalized });
        }
        prepared.push(mount);
    }

    // Commit phase: full set or none.
    for mount in prepared {
        let prefix = mount.prefix.clone();
        host.fs_mounts_mut()
            .add(mount)
            .map_err(|_| MountRegisterError::DuplicatePrefix { prefix })?;
    }
    Ok(mounts.len())
}

#[cfg(test)]
#[path = "tests/mounts_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/mounts_roots_tests.rs"]
mod roots_tests;

#[cfg(test)]
#[path = "tests/mount_files_tests.rs"]
mod files_tests;

#[cfg(test)]
#[path = "tests/windows_host_shape_tests.rs"]
mod windows_host_shape_tests;
