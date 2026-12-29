//! Host trees and their nodes for the tests of the generated volumes.

use std::path::Path;

use cellgov_testkit::scratch::{scratch_labeled, ScratchDir};

use super::host_tree::{Node, NodeKind};

/// Puts the file `path` with `bytes` below `root`, or a directory with no
/// names when `path` ends with `/`.
pub fn put(root: &Path, path: &str, bytes: &[u8]) {
    let host = root.join(path);
    if path.ends_with('/') {
        std::fs::create_dir_all(host).unwrap();
        return;
    }
    std::fs::create_dir_all(host.parent().unwrap()).unwrap();
    std::fs::write(host, bytes).unwrap();
}

/// A host tree of `files`, which the host makes in their order.
pub fn tree<'a>(files: impl IntoIterator<Item = (&'a str, &'a [u8])>) -> ScratchDir {
    let root = scratch_labeled("host_tree");
    for (path, bytes) in files {
        put(&root, path, bytes);
    }
    root
}

/// `len` bytes that differ from one unit of a volume to the next.
pub fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i / 251 + i) as u8).collect()
}

pub fn file(name: &str, size: u64) -> Node {
    Node {
        name: name.to_owned(),
        kind: NodeKind::File(size),
    }
}

pub fn directory(name: &str, nodes: Vec<Node>) -> Node {
    Node {
        name: name.to_owned(),
        kind: NodeKind::Directory(nodes),
    }
}
