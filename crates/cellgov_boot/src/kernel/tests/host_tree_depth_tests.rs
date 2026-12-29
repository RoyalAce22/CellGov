//! The depth of a host tree that gives a volume.

use super::host_tree::{walk, HostTreeError, DEPTH_LIMIT};
use super::host_tree_support::tree;
use super::{DiskVolume, FlashVolume};

/// The bytes of the smallest stack that a host gives the main thread, that of
/// Windows.
const MAIN_STACK_BYTES: usize = 1 << 20;

#[test]
fn a_tree_as_deep_as_the_longest_path_gives_each_volume_and_a_deeper_one_is_refused() {
    let deepest = "d/".repeat(DEPTH_LIMIT);
    let root = tree([(deepest.as_str(), &b""[..])]);
    std::thread::scope(|scope| {
        let volumes = || {
            DiskVolume::of_tree(&root).unwrap();
            FlashVolume::of_tree(&root).unwrap();
        };
        std::thread::Builder::new()
            .stack_size(MAIN_STACK_BYTES)
            .spawn_scoped(scope, volumes)
            .unwrap();
    });

    std::fs::create_dir(root.join(&deepest).join("e")).unwrap();
    let error = walk(&root).unwrap_err();
    assert!(
        matches!(&error, HostTreeError::Deep { path, limit: 512 } if *path == format!("{deepest}e")),
        "{error}"
    );
}
