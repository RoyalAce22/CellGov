use std::path::Path;

use cellgov_testkit::scratch::{scratch, ScratchDir};

use super::*;

const PROFILES: &str = r#"
reference = "fixture-ref"

[load]
hot_c = 80
cool_c = 72
hdd_floor_mib = 1024
wait_poll_s = 15
wait_limit_s = 1800

[profile.fixture-ref]
models = ["CECH-20"]
kernel = "cex"
firmware = "4.93"
cfw = "EvilNAT"
cobra = "8.5"
debugger_attached = false
"#;

/// A scratch workspace whose suite holds the profiles file and nothing
/// else.
fn workspace() -> ScratchDir {
    let root = scratch();
    let suite = root.join(MICRO_DIR);
    std::fs::create_dir_all(&suite).unwrap();
    std::fs::write(suite.join(CONSOLE_PROFILES_FILE), PROFILES).unwrap();
    root
}

fn microtest(root: &Path, rel: &str) -> PathBuf {
    let dir = root.join(MICRO_DIR).join(rel);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(MANIFEST_FILE), "").unwrap();
    dir
}

fn ids(suite: &MicroSuite) -> Vec<(String, EntryKind)> {
    suite
        .entries()
        .unwrap()
        .into_iter()
        .map(|entry| (entry.id, entry.kind))
        .collect()
}

#[test]
fn the_walk_finds_microtests_and_peek_captures_at_any_depth() {
    let root = workspace();
    microtest(&root, "flat_test");
    microtest(&root, "ppu/nested_test");
    std::fs::create_dir_all(&*root.join(MICRO_DIR).join("lv1_reads/peek/fixture-ref")).unwrap();
    let suite = MicroSuite::at(&root);
    assert_eq!(
        ids(&suite),
        [
            ("flat_test".to_string(), EntryKind::Microtest),
            ("lv1_reads".to_string(), EntryKind::PeekCapture),
            ("nested_test".to_string(), EntryKind::Microtest),
        ]
    );
}

#[test]
fn the_walk_skips_the_support_directories_and_stops_at_an_entry() {
    let root = workspace();
    microtest(&root, "common/not_a_test");
    microtest(&root, "toolchain/not_a_test_either");
    microtest(&root, "outer");
    microtest(&root, "outer/inner");
    let suite = MicroSuite::at(&root);
    assert_eq!(ids(&suite), [("outer".to_string(), EntryKind::Microtest)]);
}

#[test]
fn two_entries_with_one_id_are_refused() {
    let root = workspace();
    let first = microtest(&root, "ppu/same_id");
    let second = microtest(&root, "spu/same_id");
    let suite = MicroSuite::at(&root);
    match suite.entries() {
        Err(SuiteError::DuplicateId {
            id,
            first: a,
            second: b,
        }) => {
            assert_eq!(id, "same_id");
            let mut found = [a, b];
            found.sort();
            assert_eq!(found, [first, second]);
        }
        other => panic!("expected DuplicateId, got {other:?}"),
    }
}

#[test]
fn an_unknown_id_names_the_id_and_the_suite() {
    let root = workspace();
    let suite = MicroSuite::at(&root);
    match suite.test_dir("absent") {
        Err(SuiteError::Unknown { id, suite: dir }) => {
            assert_eq!(id, "absent");
            assert_eq!(dir, root.join(MICRO_DIR));
        }
        other => panic!("expected Unknown, got {other:?}"),
    }
}

#[test]
fn a_reference_capture_is_some_only_when_the_reference_profile_directory_exists() {
    let root = workspace();
    let dir = microtest(&root, "probe");
    let suite = MicroSuite::at(&root);
    assert_eq!(
        suite.reference_capture("probe", "cgov_frame.bin").unwrap(),
        None
    );
    std::fs::create_dir_all(dir.join(CAPTURE_DIR).join("other-profile")).unwrap();
    assert_eq!(
        suite.reference_capture("probe", "cgov_frame.bin").unwrap(),
        None
    );
    std::fs::create_dir_all(dir.join(CAPTURE_DIR).join("fixture-ref")).unwrap();
    assert_eq!(
        suite.reference_capture("probe", "cgov_frame.bin").unwrap(),
        Some(
            dir.join(CAPTURE_DIR)
                .join("fixture-ref")
                .join("cgov_frame.bin")
        )
    );
}

#[test]
fn a_reference_peek_is_read_under_the_peek_directory() {
    let root = workspace();
    let dir = root.join(MICRO_DIR).join("lv1_reads");
    std::fs::create_dir_all(dir.join(PEEK_DIR).join("other-profile")).unwrap();
    let suite = MicroSuite::at(&root);
    assert_eq!(suite.reference_peek("lv1_reads", "node.tsv").unwrap(), None);
    std::fs::create_dir_all(dir.join(PEEK_DIR).join("fixture-ref")).unwrap();
    assert_eq!(
        suite.reference_peek("lv1_reads", "node.tsv").unwrap(),
        Some(dir.join(PEEK_DIR).join("fixture-ref").join("node.tsv"))
    );
}

#[test]
fn find_climbs_to_the_ancestor_that_holds_the_profiles_file() {
    let root = workspace();
    let deep = root.join("crates").join("some_crate");
    std::fs::create_dir_all(&deep).unwrap();
    let found = MicroSuite::find(&deep).unwrap();
    assert_eq!(found.dir(), root.join(MICRO_DIR));
}

#[test]
fn find_refuses_a_tree_with_no_profiles_file() {
    let root = scratch();
    assert!(matches!(
        MicroSuite::find(&root),
        Err(SuiteError::NoSuite(start)) if start == *root
    ));
}

#[test]
fn the_workspace_suite_finds_every_tracked_manifest() {
    let suite = crate::micro_suite!();
    let manifests = std::fs::read_dir(suite.dir())
        .unwrap()
        .filter(|item| item.as_ref().unwrap().path().join(MANIFEST_FILE).is_file())
        .count();
    let found = suite.microtests().unwrap().len();
    assert!(found > 0, "the workspace suite holds microtests");
    assert!(
        found >= manifests,
        "the walk found {found} microtests, fewer than the {manifests} manifests one level down"
    );
}

#[test]
fn the_reference_is_the_top_level_key_and_ignores_comments_and_tables() {
    assert_eq!(
        reference_of("# head\nreference = \"a-b\"   # the one\n[profile.a-b]\n"),
        Some("a-b".to_string())
    );
    assert_eq!(reference_of("[load]\nreference = \"late\"\n"), None);
    assert_eq!(reference_of("reference = unquoted\n"), None);
    assert_eq!(reference_of("reference = \"\"\n"), None);
    assert_eq!(reference_of("references = \"x\"\n"), None);
}

#[test]
fn the_profile_names_are_the_profile_table_headers_in_order() {
    assert_eq!(
        profile_names_of("reference = \"b\"\n[load]\n[profile.b]\nx = 1\n[profile.a] # c\n"),
        ["b", "a"]
    );
}

#[test]
fn a_profiles_file_with_no_reference_is_refused() {
    let root = workspace();
    std::fs::write(root.join(MICRO_DIR).join(CONSOLE_PROFILES_FILE), "[load]\n").unwrap();
    assert!(matches!(
        MicroSuite::at(&root).reference_profile(),
        Err(SuiteError::NoReference(path)) if path == root.join(MICRO_DIR).join(CONSOLE_PROFILES_FILE)
    ));
}

#[test]
fn a_lookup_finds_a_nested_entry_and_skips_the_support_directories() {
    let root = workspace();
    let nested = microtest(&root, "spu/nested_probe");
    microtest(&root, "common/shadowed");
    let suite = MicroSuite::at(&root);
    assert_eq!(suite.test_dir("nested_probe").unwrap(), nested);
    assert!(matches!(
        suite.test_dir("shadowed"),
        Err(SuiteError::Unknown { id, .. }) if id == "shadowed"
    ));
    assert!(matches!(
        suite.test_dir("common"),
        Err(SuiteError::Unknown { id, .. }) if id == "common"
    ));
}

#[test]
fn a_file_where_a_capture_directory_belongs_is_refused() {
    let root = workspace();
    let dir = microtest(&root, "probe");
    let captures = dir.join(CAPTURE_DIR);
    std::fs::create_dir_all(&captures).unwrap();
    let profile = captures.join("fixture-ref");
    std::fs::write(&profile, "").unwrap();
    let suite = MicroSuite::at(&root);
    assert!(matches!(
        suite.reference_capture("probe", "cgov_frame.bin"),
        Err(SuiteError::NotADirectory(path)) if path == profile
    ));
    std::fs::remove_file(&profile).unwrap();
    std::fs::remove_dir(&captures).unwrap();
    std::fs::write(&captures, "").unwrap();
    assert!(matches!(
        suite.reference_capture("probe", "cgov_frame.bin"),
        Err(SuiteError::NotADirectory(path)) if path == captures
    ));
}

#[test]
fn a_suite_directory_that_is_absent_is_refused() {
    let root = scratch();
    let suite = MicroSuite::at(&root);
    assert!(matches!(
        suite.entries(),
        Err(SuiteError::Io { path, .. }) if path == root.join(MICRO_DIR)
    ));
}

#[test]
fn a_lookup_refuses_an_id_that_the_walk_never_lists() {
    let root = workspace();
    microtest(&root, "spu/nested_probe");
    microtest(&root, ".hidden_probe");
    let suite = MicroSuite::at(&root);
    for id in ["", ".hidden_probe", "spu/nested_probe", ".."] {
        assert!(
            matches!(suite.test_dir(id), Err(SuiteError::Unknown { .. })),
            "{id:?} is refused"
        );
    }
    assert_eq!(
        ids(&suite),
        [("nested_probe".to_string(), EntryKind::Microtest)]
    );
}
