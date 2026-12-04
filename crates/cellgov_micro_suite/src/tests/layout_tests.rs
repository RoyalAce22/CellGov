use std::path::Path;

use cellgov_testkit::scratch::{scratch, ScratchDir};

use super::*;

fn workspace() -> ScratchDir {
    let root = scratch();
    let suite = root.join(MICRO_DIR);
    std::fs::create_dir_all(&suite).unwrap();
    std::fs::write(
        suite.join(CONSOLE_PROFILES_FILE),
        "reference = \"fixture-ref\"\n",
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

#[test]
fn a_microtest_directly_in_the_suite_directory_is_refused() {
    let root = workspace();
    microtest(&root, "ppu/ppu_grouped");
    let flat = microtest(&root, "ppu_flat");
    match MicroSuite::at(&root).entries() {
        Err(SuiteError::Ungrouped(dir)) => assert_eq!(dir, flat),
        other => panic!("expected Ungrouped, got {other:?}"),
    }
}

#[test]
fn a_peek_capture_directly_in_the_suite_directory_is_refused() {
    let root = workspace();
    let flat = root.join(MICRO_DIR).join("lv1_reads");
    std::fs::create_dir_all(flat.join(PEEK_DIR).join("fixture-ref")).unwrap();
    match MicroSuite::at(&root).entries() {
        Err(SuiteError::Ungrouped(dir)) => assert_eq!(dir, flat),
        other => panic!("expected Ungrouped, got {other:?}"),
    }
}

#[test]
fn a_microtest_at_a_third_level_is_refused() {
    let root = workspace();
    microtest(&root, "ppu/ppu_grouped");
    let deep = microtest(&root, "ppu/issue/ppu_deep");
    match MicroSuite::at(&root).entries() {
        Err(SuiteError::TooDeep(dir)) => assert_eq!(dir, deep),
        other => panic!("expected TooDeep, got {other:?}"),
    }
}

#[test]
fn a_directory_that_holds_no_entry_is_skipped_at_either_level() {
    let root = workspace();
    let kept = microtest(&root, "spu/spu_kept");
    let micro = root.join(MICRO_DIR);
    std::fs::create_dir_all(micro.join("spu/spu_removed/build/ps3")).unwrap();
    std::fs::write(micro.join("spu/spu_removed/build/spu_removed.elf"), "").unwrap();
    std::fs::create_dir_all(micro.join("ppu_removed/build")).unwrap();
    let entries = MicroSuite::at(&root).entries().unwrap();
    let found: Vec<(String, PathBuf)> = entries.into_iter().map(|e| (e.id, e.dir)).collect();
    assert_eq!(found, [("spu_kept".to_string(), kept)]);
}

#[test]
fn the_common_directory_is_common_from_test_beside_each_microtest() {
    let root = workspace();
    let dir = microtest(&root, "lv2/lv2_probe");
    let suite = MicroSuite::at(&root);
    std::fs::create_dir_all(suite.common_dir()).unwrap();
    assert_eq!(
        std::fs::canonicalize(dir.join(COMMON_FROM_TEST)).unwrap(),
        std::fs::canonicalize(suite.common_dir()).unwrap()
    );
    assert_eq!(
        suite.common_dir(),
        root.join(MICRO_DIR).join(SUPPORT_DIR).join(COMMON_DIR)
    );
}

#[test]
fn a_lookup_of_a_microtest_directly_in_the_suite_directory_is_refused() {
    let root = workspace();
    microtest(&root, "ppu/ppu_grouped");
    let flat = microtest(&root, "ppu_flat");
    match MicroSuite::at(&root).test_dir("ppu_flat") {
        Err(SuiteError::Ungrouped(dir)) => assert_eq!(dir, flat),
        other => panic!("expected Ungrouped, got {other:?}"),
    }
}

#[test]
fn one_id_in_two_subsystem_directories_is_refused_in_name_order_by_walk_and_lookup() {
    // Byte order puts `Zsub` before `asub`; a case-folding listing, such
    // as the one NTFS gives, puts `asub` first.
    let root = workspace();
    let first = microtest(&root, "Zsub/same_id");
    let second = microtest(&root, "asub/same_id");
    let suite = MicroSuite::at(&root);
    for refusal in [
        suite.entries().map(drop),
        suite.test_dir("same_id").map(drop),
    ] {
        match refusal {
            Err(SuiteError::DuplicateId {
                id,
                first: a,
                second: b,
            }) => {
                assert_eq!(id, "same_id");
                assert_eq!((a, b), (first.clone(), second.clone()));
            }
            other => panic!("expected DuplicateId, got {other:?}"),
        }
    }
}
