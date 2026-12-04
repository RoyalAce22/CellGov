//! Title-registry directory scanning, lookup, and duplicate detection.

use super::*;
use crate::manifest::test_fixtures::{TmpDir, FIRST_RSX_WRITE_TOML, PROCESS_EXIT_TOML};

#[test]
fn registry_scans_directory_in_sorted_order() {
    let tmp = TmpDir::new("manifest_scan");
    std::fs::write(tmp.path().join("NPAA00002.toml"), FIRST_RSX_WRITE_TOML).unwrap();
    std::fs::write(tmp.path().join("NPAA00001.toml"), PROCESS_EXIT_TOML).unwrap();
    let reg = TitleRegistry::scan_dir(tmp.path()).unwrap();
    let names: Vec<&str> = reg.iter().map(|m| m.short_name.as_str()).collect();
    assert_eq!(names, vec!["proc-exit-fixture", "rsx-write-fixture"]);
    assert!(reg.by_short_name("proc-exit-fixture").is_some());
    assert!(reg.by_content_id("NPAA00002").is_some());
    assert!(reg.by_short_name("unknown").is_none());
}

/// The key two manifests in one directory share.
#[derive(Debug)]
enum Collision {
    ShortName,
    ContentId,
}

impl Collision {
    fn matches(&self, err: &ManifestError) -> bool {
        matches!(
            (self, err),
            (
                Collision::ShortName,
                ManifestError::DuplicateShortName { .. }
            ) | (
                Collision::ContentId,
                ManifestError::DuplicateContentId { .. }
            )
        )
    }
}

/// A collision row: the case, the scratch label, the `b.toml` written
/// beside [`PROCESS_EXIT_TOML`] as `a.toml`, and the key they share.
type CollisionRow = (&'static str, &'static str, fn() -> String, Collision);

const COLLISIONS: &[CollisionRow] = &[
    (
        "a second manifest with another content id and the same short name",
        "manifest_dupe_name",
        || PROCESS_EXIT_TOML.replace("NPAA00001", "NPAA99999"),
        Collision::ShortName,
    ),
    (
        "a second manifest with another short name and the same content id",
        "manifest_dupe_cid",
        || PROCESS_EXIT_TOML.replace(r#""proc-exit-fixture""#, r#""proc-exit-fixture-2""#),
        Collision::ContentId,
    ),
];

#[test]
fn a_registry_refuses_two_manifests_sharing_a_unique_key() {
    assert_eq!(COLLISIONS.len(), 2, "a collision row was added or lost");
    for (case, label, second, want) in COLLISIONS {
        let second = second();
        assert_ne!(
            second, PROCESS_EXIT_TOML,
            "{case}: the edit changed nothing"
        );
        let tmp = TmpDir::new(label);
        std::fs::write(tmp.path().join("a.toml"), PROCESS_EXIT_TOML).unwrap();
        std::fs::write(tmp.path().join("b.toml"), &second).unwrap();
        match TitleRegistry::scan_dir(tmp.path()) {
            Ok(reg) => panic!(
                "{case}: scanned {} manifests, want {want:?}\n{second}",
                reg.iter().count()
            ),
            Err(err) => assert!(
                want.matches(&err),
                "{case}: want {want:?}, got {err:?}\n{second}"
            ),
        }
    }
}

#[test]
fn registry_scan_of_missing_dir_is_empty() {
    let p = Path::new("/nonexistent/cellgov/test/path/does/not/exist");
    let reg = TitleRegistry::scan_dir(p).unwrap();
    assert!(reg.is_empty());
}

#[test]
fn known_names_csv_empty_registry_is_labelled() {
    let reg = TitleRegistry::default();
    assert_eq!(reg.known_names_csv(), "<none>");
}

#[test]
fn duplicate_detection_flags_byte_identical_files() {
    let tmp = TmpDir::new("manifest_identical_dupes");
    std::fs::write(tmp.path().join("a.toml"), PROCESS_EXIT_TOML).unwrap();
    std::fs::write(tmp.path().join("b.toml"), PROCESS_EXIT_TOML).unwrap();
    let err = TitleRegistry::scan_dir(tmp.path()).expect_err("duplicate");
    match err {
        ManifestError::DuplicateShortName {
            files_identical, ..
        }
        | ManifestError::DuplicateContentId {
            files_identical, ..
        } => assert!(files_identical, "identical files must set the hint"),
        other => panic!("unexpected error variant: {other:?}"),
    }
}
