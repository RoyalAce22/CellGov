use std::path::Path;

use cellgov_testkit::scratch::{scratch, ScratchDir};

use super::*;

const PROFILE: &str = "fixture-ref";

fn workspace() -> ScratchDir {
    let root = scratch();
    let suite = root.join(MICRO_DIR);
    std::fs::create_dir_all(&suite).unwrap();
    std::fs::write(
        suite.join(CONSOLE_PROFILES_FILE),
        format!("reference = \"{PROFILE}\"\n"),
    )
    .unwrap();
    root
}

fn microtest(root: &Path, rel: &str) -> PathBuf {
    let dir = root.join(MICRO_DIR).join(rel);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(MANIFEST_FILE), "").unwrap();
    dir
}

/// A runner capture of `dir` under the fixture profile, with no manifest.
fn capture_only(root: &Path, rel: &str) -> PathBuf {
    let dir = root.join(MICRO_DIR).join(rel);
    let capture = dir.join(CAPTURE_DIR).join(PROFILE);
    std::fs::create_dir_all(&capture).unwrap();
    std::fs::write(capture.join("result.bin"), "").unwrap();
    dir
}

#[test]
fn a_capture_with_no_manifest_in_a_subsystem_directory_is_refused_by_name() {
    let root = workspace();
    microtest(&root, "ppu/ppu_kept");
    let orphan = capture_only(&root, "ppu/ppu_lost");
    match MicroSuite::at(&root).entries() {
        Err(SuiteError::OrphanedCapture(dir)) => assert_eq!(dir, orphan),
        other => panic!("expected OrphanedCapture, got {other:?}"),
    }
}

#[test]
fn a_capture_with_no_manifest_directly_in_the_suite_directory_is_refused_by_name() {
    let root = workspace();
    microtest(&root, "ppu/ppu_kept");
    let orphan = capture_only(&root, "ppu_lost");
    match MicroSuite::at(&root).entries() {
        Err(SuiteError::OrphanedCapture(dir)) => assert_eq!(dir, orphan),
        other => panic!("expected OrphanedCapture, got {other:?}"),
    }
}

#[test]
fn a_family_with_case_captures_and_a_peek_capture_are_no_orphans() {
    let root = workspace();
    let fam = root.join(MICRO_DIR).join("ppu/fam");
    std::fs::create_dir_all(fam.join(CAPTURE_DIR).join(PROFILE).join("fam_one")).unwrap();
    std::fs::write(fam.join(MANIFEST_FILE), format!("{FAMILY_TABLE}\n")).unwrap();
    std::fs::write(fam.join(CASES_FILE), "id\none\n").unwrap();
    let peek = root.join(MICRO_DIR).join("lv1/lv1_reads");
    std::fs::create_dir_all(peek.join(PEEK_DIR).join(PROFILE)).unwrap();
    let entries = MicroSuite::at(&root).entries().unwrap();
    let found: Vec<(String, PathBuf, EntryKind)> =
        entries.into_iter().map(|e| (e.id, e.dir, e.kind)).collect();
    assert_eq!(
        found,
        [
            ("fam_one".to_string(), fam, EntryKind::Microtest),
            ("lv1_reads".to_string(), peek, EntryKind::PeekCapture),
        ]
    );
}
