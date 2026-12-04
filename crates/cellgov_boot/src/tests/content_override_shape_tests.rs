//! The content override base keeps the host-shape rule that a mount
//! override value keeps, and resolves the same way.

use super::*;
use crate::manifest::{ContentEntry, MountEntry};
use crate::mounts::{register_mounts, MountRegisterError};

const ENV: &str = "CELLGOV_TEST_SHARED_DIR";

fn manifest() -> ContentManifest {
    ContentManifest {
        override_base_env: Some(ENV.to_string()),
        files: vec![ContentEntry {
            guest_path: "/app_home/x".to_string(),
            host_path: "x".to_string(),
        }],
    }
}

fn mount_with_override(workspace: &Path, value: &str) -> Result<usize, MountRegisterError> {
    let entry = MountEntry {
        prefix: "/p".to_string(),
        host: Some("assets".to_string()),
        override_env: Some(ENV.to_string()),
    };
    let mut host = Lv2Host::new();
    register_mounts(
        &[entry],
        workspace,
        &[],
        |_| Some(value.to_string()),
        &mut host,
    )
}

fn mount_override_reason(value: &str) -> String {
    match mount_with_override(Path::new("/unused"), value) {
        Err(MountRegisterError::InvalidHost { reason, .. }) => reason,
        other => panic!("mount override {value:?}: expected InvalidHost, got {other:?}"),
    }
}

#[test]
fn a_windows_shaped_override_value_gets_the_mount_verdict() {
    let values = [
        r"D:\mods\t",
        r"\srv\s",
        "C:x",
        "C:/mods",
        "//server/share",
        "../up",
        "mods/a:b",
        "mods.",
        "mods/NUL",
    ];
    assert_eq!(values.len(), 9);
    for value in values {
        let mut host = Lv2Host::new();
        let baseline = host.fs_store().blob_count();
        let err = register_content_blobs(
            &manifest(),
            Path::new("/unused"),
            Some(value),
            &[PathBuf::from("/unused_base")],
            &mut host,
        )
        .expect_err(value);
        let ContentRegisterError::InvalidOverrideBase {
            env,
            value: got_value,
            reason,
        } = err
        else {
            panic!("{value:?}: expected InvalidOverrideBase, got {err:?}");
        };
        assert_eq!(
            (env.as_str(), got_value.as_str(), reason),
            (ENV, value, mount_override_reason(value)),
            "{value:?}"
        );
        assert_eq!(host.fs_store().blob_count(), baseline, "{value:?}");
    }
}

#[test]
fn a_leading_slash_override_value_resolves_as_a_mount_override_does() {
    let workspace = cellgov_testkit::scratch::scratch_labeled("override_shape_rooted");
    let value = "/cellgov_content_override_shape_absent";
    let mut host = Lv2Host::new();
    let err = register_content_blobs(&manifest(), &workspace, Some(value), &[], &mut host)
        .expect_err("no file under the override base");
    let ContentRegisterError::HostFileRead { host_path, .. } = err else {
        panic!("expected HostFileRead, got {err:?}");
    };
    let mount_root = match mount_with_override(&workspace, value) {
        Err(MountRegisterError::HostRootMissing { host_path, .. }) => host_path,
        other => panic!("mount override {value:?}: expected HostRootMissing, got {other:?}"),
    };
    assert_eq!(host_path, mount_root.join("x"));
    assert_eq!(host_path, PathBuf::from(value).join("x"));
}
