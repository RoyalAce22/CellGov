use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::{FsError, MountFiles, NoMountFiles};

/// One read-only mount: a guest-path prefix served from an ordered
/// list of host roots.
///
/// Construction requires a prefix that starts with `/` and at least one host root.
/// Dispatch uses the mount to read host files and list directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsMount {
    /// Guest path prefix. The constructor trims trailing slashes except for `/`.
    pub prefix: String,
    roots: Vec<PathBuf>,
}

impl FsMount {
    /// Build a mount with one root.
    ///
    /// # Errors
    ///
    /// Returns `None` for an invalid prefix. See [`Self::with_roots`].
    pub fn new(prefix: impl Into<String>, host_root: PathBuf) -> Option<Self> {
        Self::with_roots(prefix, vec![host_root])
    }

    /// Build a mount served from `roots` in probe order.
    ///
    /// An earlier root shadows a later one.
    ///
    /// # Errors
    ///
    /// Returns `None` when:
    ///
    /// - `roots` is empty.
    /// - `prefix` is empty, or does not start with `/`.
    /// - `prefix` contains a `..` segment.
    pub fn with_roots(prefix: impl Into<String>, roots: Vec<PathBuf>) -> Option<Self> {
        if roots.is_empty() {
            return None;
        }
        let mut prefix = prefix.into();
        if prefix.is_empty() || !prefix.starts_with('/') {
            return None;
        }
        if prefix.split('/').any(|seg| seg == "..") {
            return None;
        }
        while prefix.len() > 1 && prefix.ends_with('/') {
            prefix.pop();
        }
        Some(Self { prefix, roots })
    }

    /// Host roots in probe order. Never empty.
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }
}

/// Mounts in registration order and the [`MountFiles`] backend for their roots.
/// The first matching mount resolves the path.
#[derive(Debug, Clone)]
pub struct FsMountTable {
    mounts: Vec<FsMount>,
    files: Rc<dyn MountFiles>,
}

impl Default for FsMountTable {
    fn default() -> Self {
        Self {
            mounts: Vec::new(),
            files: Rc::new(NoMountFiles),
        }
    }
}

impl FsMountTable {
    /// Empty mount table on the [`NoMountFiles`] null backend.
    pub fn new() -> Self {
        Self::default()
    }

    /// Read the roots through `files` on every later lookup.
    pub fn set_files(&mut self, files: Rc<dyn MountFiles>) {
        self.files = files;
    }

    pub(crate) fn files(&self) -> &dyn MountFiles {
        self.files.as_ref()
    }

    /// Registers a mount at the end of the probe order.
    ///
    /// # Errors
    ///
    /// Returns [`FsError::MountAlreadyRegistered`] for a duplicate prefix.
    pub fn add(&mut self, mount: FsMount) -> Result<(), FsError> {
        if self.mounts.iter().any(|m| m.prefix == mount.prefix) {
            return Err(FsError::MountAlreadyRegistered);
        }
        self.mounts.push(mount);
        Ok(())
    }

    /// Returns one host path per root of the first matching mount, in probe order.
    ///
    /// The caller checks which candidate exists. Resolution skips empty and `.`
    /// segments.
    ///
    /// # Errors
    ///
    /// Returns [`FsError::PathTraversal`] for these segments on every host OS:
    ///
    /// - `..`
    /// - A segment that contains `\`.
    /// - A segment that contains `:`.
    ///
    /// The shared restriction keeps path resolution consistent across hosts.
    pub fn resolve_candidates(&self, guest_path: &str) -> Result<Option<Vec<PathBuf>>, FsError> {
        for mount in &self.mounts {
            let Some(rest) = strip_mount_prefix(guest_path, &mount.prefix) else {
                continue;
            };
            let segments = split_segments(rest)?;
            let candidates = mount
                .roots
                .iter()
                .map(|root| join_segments(root, &segments))
                .collect();
            return Ok(Some(candidates));
        }
        Ok(None)
    }

    /// Iterate registered mounts in registration order.
    pub fn mounts(&self) -> impl Iterator<Item = &FsMount> {
        self.mounts.iter()
    }
}

fn split_segments(rest: &str) -> Result<Vec<&str>, FsError> {
    let mut segments = Vec::new();
    for segment in rest.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." || segment.contains('\\') || segment.contains(':') {
            return Err(FsError::PathTraversal);
        }
        segments.push(segment);
    }
    Ok(segments)
}

fn join_segments(root: &Path, segments: &[&str]) -> PathBuf {
    let mut host = root.to_path_buf();
    for segment in segments {
        host.push(segment);
    }
    host
}

/// Match `guest_path` against `prefix`, succeeding on exact match
/// or `prefix + '/'`. The root mount `/` matches any path starting
/// with `/`, stripping the leading slash.
fn strip_mount_prefix<'a>(guest_path: &'a str, prefix: &str) -> Option<&'a str> {
    if guest_path == prefix {
        return Some("");
    }
    if prefix == "/" {
        return guest_path.strip_prefix('/');
    }
    let with_slash_len = prefix.len() + 1;
    if guest_path.len() >= with_slash_len
        && guest_path.starts_with(prefix)
        && guest_path.as_bytes()[prefix.len()] == b'/'
    {
        Some(&guest_path[with_slash_len..])
    } else {
        None
    }
}

#[cfg(test)]
#[path = "tests/mount_tests.rs"]
mod tests;
