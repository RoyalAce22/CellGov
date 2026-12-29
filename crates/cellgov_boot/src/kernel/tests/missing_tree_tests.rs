//! A host tree that is not there gives no volume.

use std::path::Path;

use super::host_tree::HostTreeError;
use super::host_tree_support::tree;
use super::{DiskVolume, DiskVolumeError, FlashVolume, FlashVolumeError};

/// The error of the host tree for which a volume refuses `root`.
type Refusal = fn(&Path) -> Option<HostTreeError>;

#[test]
fn a_missing_tree_gives_no_volume() {
    let root = tree([]);
    // Sorted by the name of the tree.
    let rows: [(&str, Refusal); 2] = [
        ("dev_flash", |root| match FlashVolume::of_tree(root) {
            Err(FlashVolumeError::Tree(error)) => Some(error),
            _ => None,
        }),
        ("dev_hdd0", |root| match DiskVolume::of_tree(root) {
            Err(DiskVolumeError::Tree(error)) => Some(error),
            _ => None,
        }),
    ];
    for (name, refusal) in rows {
        let missing = root.join(name);
        let error = refusal(&missing);
        assert!(
            matches!(&error, Some(HostTreeError::List { path, .. }) if *path == missing),
            "{name}: {error:?}"
        );
    }
}
