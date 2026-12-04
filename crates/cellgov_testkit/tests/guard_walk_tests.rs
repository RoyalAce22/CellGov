//! Which directories the guards' shared file walk enters.

mod common;

use common::{is_skipped_dir, workspace_root};

fn testkit_dir() -> std::path::PathBuf {
    workspace_root().join("crates").join("cellgov_testkit")
}

#[test]
fn a_target_directory_under_src_is_walked() {
    assert!(
        !is_skipped_dir(&testkit_dir().join("src").join("target")),
        "a `target` directory under src/ is a module, not build output"
    );
}

#[test]
fn a_target_directory_beside_a_manifest_is_skipped() {
    assert!(
        is_skipped_dir(&testkit_dir().join("target")),
        "a `target` directory beside a Cargo.toml is build output"
    );
}

#[test]
fn a_directory_beside_a_manifest_that_is_not_named_target_is_walked() {
    assert!(
        !is_skipped_dir(&testkit_dir().join("tests")),
        "only `target` is build output beside a Cargo.toml"
    );
}

#[test]
fn a_dot_directory_is_skipped() {
    assert!(
        is_skipped_dir(&testkit_dir().join(".hidden")),
        "a directory whose name starts with `.` is not source"
    );
}
