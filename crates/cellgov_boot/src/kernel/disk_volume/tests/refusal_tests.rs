//! The trees at and past the limits of the volume.

use super::geometry::{Geometry, DEV_HDD0};
use super::place::place;
use super::support::{directory, file, SMALL};
use crate::kernel::host_tree::Node;

/// The bytes of a file whose inode uses each block that its first two
/// indirect pointers can name.
const LARGEST: u64 = (12 + 2048 + 2048 * 2048) * 16384;

/// `count` files of no bytes.
fn empty_files(count: usize) -> Vec<Node> {
    (0..count).map(|n| file(&format!("{n}"), 0)).collect()
}

/// `count` directories with no name.
fn directories(count: usize) -> Vec<Node> {
    let name = |n| format!("{n}");
    (0..count).map(|n| directory(&name(n), vec![])).collect()
}

/// The data blocks of [`SMALL`]: 54 in the first group, 5 and 55 in each
/// other whole one, and 5 and 6 in the last one.
const SMALL_BLOCKS: u64 = 54 + 3 * (5 + 55) + 5 + 6;

/// The bytes of the largest file of [`SMALL`]. The root directory takes one
/// block, and the pointers after the first 12 take another.
const SMALL_LARGEST: u64 = (SMALL_BLOCKS - 2) * 16384;

#[test]
fn a_tree_that_the_volume_cannot_hold_is_refused_by_name() {
    let long = "\u{e9}".repeat(128);
    // Sorted by the message.
    let rows: Vec<(Geometry, Vec<Node>, String)> = vec![
        (
            DEV_HDD0,
            vec![file("big", LARGEST + 1)],
            "big has 68753227777 bytes, and a file of the volume has at most 68753227776".into(),
        ),
        (
            DEV_HDD0,
            vec![directory("d", directories(32_766))],
            "the directory \"d\" holds more than 32765 directories".into(),
        ),
        (
            DEV_HDD0,
            vec![directory("d", vec![file(&long, 1)])],
            format!("the name of d/{long} has 256 bytes, and the volume holds at most 255"),
        ),
        (
            SMALL,
            vec![file("a", SMALL_LARGEST + 1)],
            "the volume has no room for a".into(),
        ),
        (
            SMALL,
            vec![file("a", SMALL_LARGEST), directory("b", vec![])],
            "the volume has no room for b".into(),
        ),
        (
            SMALL,
            vec![directory("d", empty_files(638))],
            "the volume has no room for d/98".into(),
        ),
    ];
    for (geometry, nodes, message) in rows {
        let Err(error) = place(&nodes, geometry) else {
            panic!("{message}: the tree has a place");
        };
        assert_eq!(error.to_string(), message);
    }
}

#[test]
fn a_tree_that_just_fits_has_a_place() {
    let rows = [
        (DEV_HDD0, file("big", LARGEST)),
        (DEV_HDD0, directory("d", directories(32_765))),
        (DEV_HDD0, file(&"n".repeat(255), 1)),
        // With the root and "d", these files use all 640 inodes but the
        // first two.
        (SMALL, directory("d", empty_files(636))),
        (SMALL, file("a", SMALL_LARGEST)),
    ];
    for (row, (geometry, node)) in rows.into_iter().enumerate() {
        if let Err(error) = place(&[node], geometry) {
            panic!("row {row}: {error}");
        }
    }
}
