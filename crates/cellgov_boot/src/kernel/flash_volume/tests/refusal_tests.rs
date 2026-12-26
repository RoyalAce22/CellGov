//! The trees that give no volume.

use super::geometry::DEV_FLASH;
use super::place::Placed;
use super::support::tree;
use super::tree::{Node, NodeKind};
use super::{FlashVolume, FlashVolumeError};

#[cfg(windows)]
#[path = "held_file_tests.rs"]
mod held;

/// The place of each node of `root` in the `/dev_flash` volume.
fn place(root: &[Node]) -> Result<Placed, FlashVolumeError> {
    super::place::place(root, DEV_FLASH)
}

fn file(name: &str, size: u64) -> Node {
    Node {
        name: name.to_owned(),
        kind: NodeKind::File(size),
    }
}

fn directory(name: &str, nodes: Vec<Node>) -> Node {
    Node {
        name: name.to_owned(),
        kind: NodeKind::Directory(nodes),
    }
}

/// `count` files of no bytes, each with one directory entry.
fn short_files(count: usize) -> Vec<Node> {
    (0..count).map(|n| file(&format!("{n}"), 0)).collect()
}

/// The clusters of the volume, in bytes.
const ROOM: u64 = 51_081 * 4096;

/// A directory `d` of `count` names that each give the base ABCDEFGH, for
/// which the tails end at 999,999.
fn one_base(count: u32) -> Vec<Node> {
    let files = (0..count).map(|n| file(&format!("abcdefgh{n:07}"), 0));
    vec![directory("d", files.collect())]
}

#[test]
fn a_tree_that_the_volume_cannot_hold_is_refused_by_name() {
    let long = "n".repeat(256);
    let wide = "\u{e9}".repeat(200);
    let in_d = |name: &str| vec![directory("d", vec![file(name, 1)])];
    // Sorted by the message.
    let rows: Vec<(Vec<Node>, String)> = vec![
        (
            vec![file("abc", 1), file("ABC", 1)],
            "abc has the same short name as another entry of its directory".into(),
        ),
        (
            vec![file("big", 1 << 32)],
            "big has 4294967296 bytes, and a file of the volume has at most 4294967295".into(),
        ),
        (
            one_base(1_000_000),
            "no numeric tail is left for the short name of d/abcdefgh0999999".into(),
        ),
        (
            in_d(&long),
            format!("the name of d/{long} has 256 characters, and the volume holds at most 255"),
        ),
        (
            short_files(512),
            "the root directory needs 513 entries, and it holds 512".into(),
        ),
        (in_d("a."), "the volume cannot hold the name of d/a.".into()),
        (
            in_d("a?b"),
            "the volume cannot hold the name of d/a?b".into(),
        ),
        (
            in_d("\u{e9}"),
            "the volume cannot hold the name of d/\u{e9}".into(),
        ),
        (
            // The limit of a name counts its characters, 200 here in 400 bytes.
            in_d(&wide),
            format!("the volume cannot hold the name of d/{wide}"),
        ),
        (
            vec![file("a", ROOM), directory("b", vec![])],
            "the volume has no room for b: it needs 1 clusters, and 0 are left".into(),
        ),
        (
            vec![file("a", 1), file("b", ROOM)],
            "the volume has no room for b: it needs 51081 clusters, and 51080 are left".into(),
        ),
    ];
    assert_eq!(rows.len(), 11);
    for (root, message) in rows {
        // Not `expect_err`, which prints a whole volume of a million names.
        let Err(error) = place(&root) else {
            panic!("{message}: the tree has a place");
        };
        assert_eq!(error.to_string(), message, "{message}");
    }
}

#[test]
fn a_tree_that_just_fits_has_a_place() {
    let root = place(&short_files(511)).unwrap();
    assert!(root.runs.is_empty());
    // ".", "..", 125 names and the end entry fill one cluster.
    let one = place(&[directory("d", short_files(125))]).unwrap();
    assert_eq!(one.head[516..520], [0xFF, 0xFF, 0, 0]);
    let whole = place(&[file("a", ROOM)]).unwrap();
    assert_eq!(whole.runs.len(), 1);
    // The table entries of the last two clusters, 51,081 and 51,082.
    let last = 512 + 2 * 51_081;
    assert_eq!(whole.head[last..last + 6], [0x8A, 0xC7, 0xFF, 0xFF, 0, 0]);
    place(&[directory("d", vec![file(&"n".repeat(255), 1)])]).unwrap();
    place(&one_base(999_999)).unwrap();
}

#[test]
fn the_order_in_which_the_host_lists_a_directory_has_no_effect() {
    let nodes = || {
        vec![
            file("b+1", 1),
            directory("a", vec![file("c+1", 1), file("c,1", 2)]),
            file("b,1", 2),
        ]
    };
    let mut backwards = nodes();
    backwards.reverse();
    if let NodeKind::Directory(inner) = &mut backwards[1].kind {
        inner.reverse();
    }
    assert_eq!(place(&nodes()).unwrap(), place(&backwards).unwrap());
}

#[test]
fn a_missing_tree_gives_no_volume() {
    let root = tree([]);
    let missing = root.join("dev_flash");
    let error = FlashVolume::of_tree(&missing).unwrap_err();
    assert!(
        matches!(&error, FlashVolumeError::List { path, .. } if *path == missing),
        "{error}"
    );
}

#[test]
fn a_name_that_is_not_unicode_gives_no_volume() {
    #[cfg(unix)]
    let name: std::ffi::OsString = std::os::unix::ffi::OsStringExt::from_vec(vec![b'a', 0xFF]);
    #[cfg(windows)]
    let name: std::ffi::OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0x61, 0xD800]);
    let root = tree([("d/", &b""[..])]);
    std::fs::write(root.join("d").join(name), b"file").unwrap();
    assert_eq!(
        FlashVolume::of_tree(&root).unwrap_err().to_string(),
        "the volume cannot hold the name of d/a\u{FFFD}"
    );
}

#[cfg(unix)]
#[test]
fn a_link_in_the_tree_gives_no_volume() {
    let root = tree([("d/file", &b"file"[..])]);
    std::os::unix::fs::symlink(root.join("d/file"), root.join("d/link")).unwrap();
    let error = FlashVolume::of_tree(&root).unwrap_err();
    assert_eq!(
        error.to_string(),
        "d/link is neither a file nor a directory"
    );
}
