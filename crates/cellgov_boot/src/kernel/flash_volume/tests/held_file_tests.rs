//! A tree with a file that the host does not open.
//!
//! Windows only: an open with no share mode holds the file. Unix has no such
//! hold, and a test cannot count on a refusal from the file's permissions.

use std::os::windows::fs::OpenOptionsExt;

use cellgov_lv1::SectorSourceError;

use super::*;

#[test]
fn a_file_that_the_host_does_not_open_gives_no_volume() {
    let root = tree([("a", &b"a"[..])]);
    let _held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(root.join("a"))
        .unwrap();
    let error = FlashVolume::of_tree(&root).unwrap_err();
    assert!(
        matches!(
            &error,
            FlashVolumeError::Content(SectorSourceError::Unreadable { name, .. }) if name == "a"
        ),
        "{error}"
    );
}
