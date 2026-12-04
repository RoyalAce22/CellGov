//! The answer a content entry's `host_path` gets for each host-path
//! shape, the same on every host.

use super::*;
use crate::manifest::ContentEntry;

fn scratch(name: &str) -> cellgov_testkit::scratch::ScratchDir {
    cellgov_testkit::scratch::scratch_labeled(name)
}

fn manifest(host_path: &str) -> ContentManifest {
    ContentManifest {
        override_base_env: None,
        files: vec![ContentEntry {
            guest_path: "/app_home/x".to_string(),
            host_path: host_path.to_string(),
        }],
    }
}

fn register_under_two_bases(label: &str, host_path: &str) -> ContentRegisterError {
    let first = scratch(&format!("{label}_first"));
    let second = scratch(&format!("{label}_second"));
    let mut host = Lv2Host::new();
    register_content_blobs(
        &manifest(host_path),
        Path::new("/unused"),
        None,
        &[first.to_path_buf(), second.to_path_buf()],
        &mut host,
    )
    .expect_err("no base holds the entry")
}

#[test]
fn a_leading_slash_host_path_resolves_to_itself_and_is_probed_once() {
    let raw = "/cellgov_content_host_shape_absent/x";
    let err = register_under_two_bases("shape_slash", raw);
    let ContentRegisterError::HostFileRead {
        host_path,
        also_probed,
        source,
        ..
    } = err
    else {
        panic!("expected HostFileRead, got {err:?}");
    };
    assert_eq!(host_path, PathBuf::from(raw));
    assert_eq!(also_probed, Vec::<PathBuf>::new());
    assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
}

const BACKSLASH: &str =
    "host must not contain '\\' (backslash); use POSIX-shape forward slashes only";
const NOT_POSIX: &str =
    "host must use POSIX shape; rewrite with forward slashes and a leading '/' for an absolute path";

/// Assert that the provider refuses `raw` for `reason` before it reads any base.
fn assert_refused(label: &str, raw: &str, reason: &str) {
    let err = register_under_two_bases(label, raw);
    let ContentRegisterError::InvalidHostPath {
        guest_path,
        host_path,
        reason: got,
    } = err
    else {
        panic!("expected InvalidHostPath for {raw:?}, got {err:?}");
    };
    assert_eq!(
        (guest_path.as_str(), host_path.as_str(), got.as_str()),
        ("/app_home/x", raw, reason)
    );
}

#[test]
fn a_backslash_rooted_host_path_is_refused() {
    assert_refused("shape_backslash_root", "\\x", BACKSLASH);
}

#[test]
fn a_drive_relative_host_path_is_refused() {
    assert_refused("shape_drive_relative", "C:x", NOT_POSIX);
}

#[test]
fn a_drive_absolute_host_path_is_refused() {
    assert_refused("shape_drive_absolute", "C:\\x", BACKSLASH);
}

#[test]
fn a_forward_slash_drive_host_path_is_refused() {
    assert_refused("shape_drive_slash", "C:/x", NOT_POSIX);
}

#[test]
fn a_unc_host_path_is_refused() {
    assert_refused("shape_unc", "\\\\server\\share\\x", BACKSLASH);
}

#[test]
fn a_dot_dot_host_path_is_refused() {
    assert_refused(
        "shape_dot_dot",
        "../x",
        "host must not contain '..' segments",
    );
}

#[test]
fn an_empty_host_path_is_refused() {
    assert_refused("shape_empty", "", "host string is empty");
}

#[test]
fn a_refused_later_entry_stops_the_boot_before_any_entry_registers() {
    let base = scratch("shape_refused_later_base");
    std::fs::write(base.join("first.xml"), b"<a/>").unwrap();
    let manifest = ContentManifest {
        override_base_env: None,
        files: vec![
            ContentEntry {
                guest_path: "/app_home/first.xml".to_string(),
                host_path: "first.xml".to_string(),
            },
            ContentEntry {
                guest_path: "/app_home/x".to_string(),
                host_path: "C:x".to_string(),
            },
        ],
    };
    let mut host = Lv2Host::new();
    let baseline = host.fs_store().blob_count();
    let err = register_content_blobs(
        &manifest,
        Path::new("/unused"),
        None,
        &[base.to_path_buf()],
        &mut host,
    )
    .expect_err("the second entry is refused");
    assert!(
        matches!(&err, ContentRegisterError::InvalidHostPath { guest_path, .. }
            if guest_path == "/app_home/x"),
        "{err:?}"
    );
    assert_eq!(host.fs_store().blob_count(), baseline);
    assert_eq!(host.fs_store().lookup_blob("/app_home/first.xml"), None);
}
