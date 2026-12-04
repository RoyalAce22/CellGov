use std::path::Path;

use cellgov_testkit::scratch::{scratch, ScratchDir};

use super::*;

const PROFILES: &str = "reference = \"fixture-ref\"\n\n[profile.fixture-ref]\nkernel = \"cex\"\n";

const HEADER: &str = "id\tasm\twords\tinputs\trecord\tmay_end_process";

fn workspace() -> ScratchDir {
    let root = scratch();
    let suite = root.join(MICRO_DIR);
    std::fs::create_dir_all(&suite).unwrap();
    std::fs::write(suite.join(CONSOLE_PROFILES_FILE), PROFILES).unwrap();
    root
}

/// A family `name` under the suite whose case table holds `rows`.
fn family(root: &Path, name: &str, rows: &[&str]) -> PathBuf {
    let dir = root.join(MICRO_DIR).join("ppu").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(MANIFEST_FILE),
        format!("[test]\nname = \"{name}\"\n\n{FAMILY_TABLE} # one case per row\n"),
    )
    .unwrap();
    let mut table = format!("{HEADER}\n");
    for row in rows {
        table.push_str(&format!("{row}\tnop\t0x60000000\t-\t-\t1\n"));
    }
    std::fs::write(dir.join(CASES_FILE), table).unwrap();
    dir
}

#[test]
fn each_family_row_is_an_entry_and_the_family_is_none() {
    let root = workspace();
    let dir = family(&root, "fam", &["b_row", "a1"]);
    let entries = MicroSuite::at(&root).entries().unwrap();
    let found: Vec<(String, PathBuf, Option<String>)> =
        entries.into_iter().map(|e| (e.id, e.dir, e.row)).collect();
    assert_eq!(
        found,
        [
            ("fam_a1".to_string(), dir.clone(), Some("a1".to_string())),
            ("fam_b_row".to_string(), dir, Some("b_row".to_string())),
        ]
    );
}

#[test]
fn a_family_case_has_its_own_build_capture_and_peek_directories_and_one_row_table() {
    let root = workspace();
    let dir = family(&root, "fam", &["one", "two"]);
    let suite = MicroSuite::at(&root);
    let entry = suite.entry("fam_two").unwrap();
    assert_eq!(entry.dir, dir);
    assert_eq!(entry.manifest_path(), dir.join(MANIFEST_FILE));
    assert_eq!(entry.build_dir(), dir.join(BUILD_DIR).join("fam_two"));
    assert_eq!(
        entry.capture_dir("p"),
        dir.join(CAPTURE_DIR).join("p").join("fam_two")
    );
    assert_eq!(
        entry.peek_dir("p"),
        dir.join(PEEK_DIR).join("p").join("fam_two")
    );
    assert!(matches!(
        suite.entry("fam_three"),
        Err(SuiteError::Unknown { id, .. }) if id == "fam_three"
    ));
    assert_eq!(suite.test_dir("fam_two").unwrap(), dir);
    assert_eq!(
        suite.case_table("fam_two").unwrap(),
        format!("{HEADER}\ntwo\tnop\t0x60000000\t-\t-\t1\n")
    );
    assert!(matches!(
        suite.entry("fam"),
        Err(SuiteError::Unknown { id, .. }) if id == "fam"
    ));
}

#[test]
fn a_family_case_reference_capture_is_its_directory_under_the_profile() {
    let root = workspace();
    let dir = family(&root, "fam", &["one", "two"]);
    let suite = MicroSuite::at(&root);
    let profile = dir.join(CAPTURE_DIR).join("fixture-ref");
    std::fs::create_dir_all(profile.join("fam_one")).unwrap();
    assert_eq!(
        suite.reference_capture_dir("fam_one").unwrap(),
        Some(profile.join("fam_one"))
    );
    assert_eq!(suite.reference_capture_dir("fam_two").unwrap(), None);
}

#[test]
fn a_family_case_reference_peek_is_its_directory_under_the_peek_profile() {
    let root = workspace();
    let dir = family(&root, "fam", &["one", "two"]);
    let suite = MicroSuite::at(&root);
    let profile = dir.join(PEEK_DIR).join("fixture-ref");
    std::fs::create_dir_all(profile.join("fam_one")).unwrap();
    assert_eq!(
        suite.reference_peek_dir("fam_one").unwrap(),
        Some(profile.join("fam_one"))
    );
    assert_eq!(
        suite.reference_peek("fam_one", "node.tsv").unwrap(),
        Some(profile.join("fam_one").join("node.tsv"))
    );
    assert_eq!(suite.reference_peek_dir("fam_two").unwrap(), None);
    assert_eq!(suite.reference_capture_dir("fam_one").unwrap(), None);
}

#[test]
fn a_family_case_whose_row_left_the_table_refuses_its_case_table() {
    let root = workspace();
    let dir = family(&root, "fam", &["one", "two"]);
    let entry = MicroSuite::at(&root).entry("fam_two").unwrap();
    std::fs::write(
        dir.join(CASES_FILE),
        format!("{HEADER}\none\tnop\t0x60000000\t-\t-\t1\n"),
    )
    .unwrap();
    match entry.case_table() {
        Err(SuiteError::CaseRow { table, row }) => {
            assert_eq!(table, dir.join(CASES_FILE));
            assert_eq!(row, "two");
        }
        other => panic!("expected CaseRow, got {other:?}"),
    }
}

#[test]
fn a_family_case_and_a_microtest_with_one_id_are_refused() {
    let root = workspace();
    family(&root, "fam", &["one"]);
    let other = root.join(MICRO_DIR).join("spu").join("fam_one");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join(MANIFEST_FILE), "").unwrap();
    assert!(matches!(
        MicroSuite::at(&root).entries(),
        Err(SuiteError::DuplicateId { id, .. }) if id == "fam_one"
    ));
}

#[test]
fn a_family_row_whose_id_is_no_name_is_refused() {
    for bad in ["has-dash", "", "sp ace", "caf\u{e9}", "../up"] {
        let root = workspace();
        let dir = family(&root, "fam", &[bad]);
        match MicroSuite::at(&root).entries() {
            Err(SuiteError::CaseRow { table, row }) => {
                assert_eq!(table, dir.join(CASES_FILE));
                assert_eq!(row, bad);
            }
            other => panic!("{bad:?}: expected CaseRow, got {other:?}"),
        }
        match MicroSuite::at(&root).entry("fam_x") {
            Err(SuiteError::CaseRow { table, row }) => {
                assert_eq!(table, dir.join(CASES_FILE));
                assert_eq!(row, bad);
            }
            other => panic!("{bad:?}: expected CaseRow from the lookup, got {other:?}"),
        }
    }
}

#[test]
fn a_family_with_two_rows_of_one_id_is_refused_by_the_case_lookup() {
    let root = workspace();
    let dir = family(&root, "fam", &["one", "two", "one"]);
    let refused = |result: Result<_, SuiteError>| match result {
        Err(SuiteError::DuplicateCaseRow { table, row }) => {
            assert_eq!(table, dir.join(CASES_FILE));
            assert_eq!(row, "one");
        }
        other => panic!("expected DuplicateCaseRow, got {other:?}"),
    };
    refused(family_cases(&dir).map(drop));
    refused(MicroSuite::at(&root).entry("fam_one").map(drop));
}

#[test]
fn a_family_whose_table_holds_no_row_is_refused_by_the_walk() {
    let root = workspace();
    let dir = family(&root, "fam", &[]);
    match MicroSuite::at(&root).entries() {
        Err(SuiteError::EmptyFamily { table }) => assert_eq!(table, dir.join(CASES_FILE)),
        other => panic!("expected EmptyFamily, got {other:?}"),
    }
}

#[test]
fn only_an_uncommented_family_header_declares_a_family() {
    assert!(declares_family("[test]\n  [family]  # cases\n"));
    assert!(!declares_family("# [family]\n[test]\n"));
    assert!(!declares_family("[family.x]\n"));
}
