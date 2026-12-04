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

/// A family at `rel` whose case table holds the one row `row`.
fn family(root: &Path, rel: &str, row: &str) -> PathBuf {
    let dir = root.join(MICRO_DIR).join(rel);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(MANIFEST_FILE), format!("{FAMILY_TABLE}\n")).unwrap();
    std::fs::write(dir.join(CASES_FILE), format!("id\n{row}\n")).unwrap();
    dir
}

/// The ID and the two directories of a [`SuiteError::DuplicateId`].
fn duplicate(result: Result<SuiteEntry, SuiteError>) -> (String, PathBuf, PathBuf) {
    match result {
        Err(SuiteError::DuplicateId { id, first, second }) => (id, first, second),
        other => panic!("expected DuplicateId, got {other:?}"),
    }
}

#[test]
fn a_lookup_refuses_a_plain_id_held_by_two_subsystem_directories_through_each_accessor() {
    let root = workspace();
    let first = microtest(&root, "lv2/shared_probe");
    let second = microtest(&root, "ppu/shared_probe");
    let suite = MicroSuite::at(&root);
    let expected = ("shared_probe".to_string(), first, second);
    assert_eq!(duplicate(suite.entry("shared_probe")), expected);
    assert!(matches!(
        suite.test_dir("shared_probe"),
        Err(SuiteError::DuplicateId { .. })
    ));
    assert!(matches!(
        suite.build_dir("shared_probe"),
        Err(SuiteError::DuplicateId { .. })
    ));
}

#[test]
fn a_lookup_refuses_a_family_case_and_a_plain_entry_in_two_subsystem_directories() {
    let root = workspace();
    let plain = microtest(&root, "lv2/fam_one");
    let fam = family(&root, "ppu/fam", "one");
    assert_eq!(
        duplicate(MicroSuite::at(&root).entry("fam_one")),
        ("fam_one".to_string(), plain, fam)
    );
}

#[test]
fn a_lookup_refuses_a_family_case_and_a_plain_entry_in_one_subsystem_directory() {
    let root = workspace();
    let fam = family(&root, "ppu/fam", "one");
    let plain = microtest(&root, "ppu/fam_one");
    let suite = MicroSuite::at(&root);
    let expected = ("fam_one".to_string(), fam, plain);
    assert_eq!(duplicate(suite.entry("fam_one")), expected);
    match suite.entries() {
        Err(SuiteError::DuplicateId { id, first, second }) => {
            assert_eq!((id, first, second), expected);
        }
        other => panic!("expected DuplicateId, got {other:?}"),
    }
}

#[test]
fn a_unique_id_resolves_beside_other_subsystem_directories() {
    let root = workspace();
    microtest(&root, "lv2/lv2_other");
    let probe = microtest(&root, "ppu/ppu_probe");
    let fam = family(&root, "spu/spu_fam", "one");
    let suite = MicroSuite::at(&root);
    assert_eq!(suite.test_dir("ppu_probe").unwrap(), probe);
    assert_eq!(suite.test_dir("spu_fam_one").unwrap(), fam);
}

#[test]
fn a_peek_capture_whose_name_starts_an_id_is_no_family_candidate() {
    let root = workspace();
    let peek = root.join(MICRO_DIR).join("lv1/lv1_reads");
    std::fs::create_dir_all(peek.join(PEEK_DIR).join("fixture-ref")).unwrap();
    let probe = microtest(&root, "ppu/lv1_reads_probe");
    assert_eq!(
        MicroSuite::at(&root).test_dir("lv1_reads_probe").unwrap(),
        probe
    );
}
