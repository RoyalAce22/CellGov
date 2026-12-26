//! The names and the sizes of the files of a host tree.

use std::path::{Path, PathBuf};

use super::FlashVolumeError;

/// One name of a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Node {
    /// The name, as the host gives it.
    pub name: String,
    /// What the name is.
    pub kind: NodeKind,
}

/// What a name of a directory is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum NodeKind {
    /// A file of this many bytes.
    File(u64),
    /// A directory with these names, in no fixed order.
    Directory(Vec<Node>),
}

/// The path of `name` in the directory `parent` of the tree. The root is
/// the empty path.
pub(super) fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// The host path of `path`, which [`join`] made, below `root`.
pub(super) fn host_path(root: &Path, path: &str) -> PathBuf {
    let mut host = root.to_path_buf();
    host.extend(path.split('/'));
    host
}

/// Whether `nodes` or a directory below them holds a file.
pub(super) fn holds_file(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match &node.kind {
        NodeKind::File(_) => true,
        NodeKind::Directory(nodes) => holds_file(nodes),
    })
}

/// The names below `root`.
///
/// # Errors
///
/// Returns a [`FlashVolumeError`] in these cases:
/// - the host does not list a directory or inspect an entry;
/// - an entry is a link or another special file;
/// - a name is not Unicode.
pub(super) fn walk(root: &Path) -> Result<Vec<Node>, FlashVolumeError> {
    directory(root, "")
}

fn directory(host: &Path, path: &str) -> Result<Vec<Node>, FlashVolumeError> {
    let list = |source| FlashVolumeError::List {
        path: host.to_path_buf(),
        source,
    };
    let mut nodes = Vec::new();
    for entry in std::fs::read_dir(host).map_err(list)? {
        let entry = entry.map_err(list)?;
        let at = entry.path();
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return Err(FlashVolumeError::Name {
                path: join(path, &name.to_string_lossy()),
            });
        };
        let inside = join(path, name);
        let metadata =
            std::fs::symlink_metadata(&at).map_err(|source| FlashVolumeError::Inspect {
                path: at.clone(),
                source,
            })?;
        let kind = if metadata.is_file() {
            NodeKind::File(metadata.len())
        } else if metadata.is_dir() {
            NodeKind::Directory(directory(&at, &inside)?)
        } else {
            return Err(FlashVolumeError::Special { path: inside });
        };
        nodes.push(Node {
            name: name.to_owned(),
            kind,
        });
    }
    Ok(nodes)
}
