//! The selection flags that a bench forwards to a child run.

use std::path::PathBuf;

use super::*;

fn selection(fw: Option<&str>, game_ver: Option<&str>, dir: Option<&str>) -> BootSelection {
    BootSelection {
        fw: fw.map(str::to_string),
        game_ver: game_ver.map(str::to_string),
        firmware_dir: dir.map(PathBuf::from),
    }
}

#[test]
fn the_selection_capture_carries_every_flag_a_child_re_resolves_from() {
    let owned = selection_args(
        &selection(Some("4.91"), Some("02.51"), None),
        Some(Path::new("elsewhere/dev_hdd0")),
    );
    let owned = owned.expect("selection paths resolve");
    let selection = owned.as_args();
    assert_eq!(selection.vfs_root, Some("elsewhere/dev_hdd0"));
    assert_eq!(selection.fw, Some("4.91"));
    assert_eq!(selection.game_ver, Some("02.51"));
    assert_eq!(selection.firmware_dir, None);
}

#[test]
fn an_invocation_naming_no_selection_flag_captures_none_of_them() {
    let owned = selection_args(&selection(None, None, None), None);
    let owned = owned.expect("selection paths resolve");
    let selection = owned.as_args();
    assert_eq!(selection.vfs_root, None);
    assert_eq!(selection.fw, None);
    assert_eq!(selection.game_ver, None);
    assert_eq!(selection.firmware_dir, None);
}
