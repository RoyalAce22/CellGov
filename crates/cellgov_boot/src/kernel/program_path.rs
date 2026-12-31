//! The search of a host tree for the files that start with a program's SELF
//! header.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use super::host_tree::{host_path, join, walk, HostTreeError, Node, NodeKind};

/// The paths below `root` of the files that start with the SELF header
/// `header`, in byte order. Each path has `/` between its names.
///
/// Copies of one program have one header, so there can be more than one.
///
/// # Errors
///
/// Returns a [`HostTreeError`] in these cases:
/// - the host cannot list the tree or inspect one of its entries;
/// - the tree holds a link, another special file or a name that is not
///   Unicode, or has too many directories in a path;
/// - the host cannot read the start of a file that is long enough.
pub fn program_paths(root: &Path, header: &[u8]) -> Result<Vec<String>, HostTreeError> {
    let mut found = Vec::new();
    search(root, "", &walk(root)?, header, &mut found)?;
    found.sort();
    Ok(found)
}

/// Appends to `found` the path of each file at or below `nodes` that starts
/// with `header`. `nodes` holds the names of the directory `path`.
fn search(
    root: &Path,
    path: &str,
    nodes: &[Node],
    header: &[u8],
    found: &mut Vec<String>,
) -> Result<(), HostTreeError> {
    for node in nodes {
        let inside = join(path, &node.name);
        match &node.kind {
            NodeKind::Directory(below) => search(root, &inside, below, header, found)?,
            NodeKind::File(size) if *size < header.len() as u64 => {}
            NodeKind::File(_) => {
                found.extend(starts_with(host_path(root, &inside), header)?.then_some(inside));
            }
        }
    }
    Ok(())
}

/// Whether the host file `host`, of at least the length of `header`, starts
/// with `header`.
fn starts_with(host: PathBuf, header: &[u8]) -> Result<bool, HostTreeError> {
    let mut start = vec![0; header.len()];
    File::open(&host)
        .and_then(|mut file| file.read_exact(&mut start))
        .map_err(|source| HostTreeError::Inspect { path: host, source })?;
    Ok(start == header)
}

#[cfg(test)]
#[path = "tests/program_path_tests.rs"]
mod tests;
