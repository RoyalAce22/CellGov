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
fn the_walk_finds_microtests_and_peek_captures_in_the_subsystem_directories() {
    let root = workspace();
    microtest(&root, "spu/spu_test");
    microtest(&root, "ppu/ppu_test");
    std::fs::create_dir_all(&*root.join(MICRO_DIR).join("lv1/lv1_reads/peek/fixture-ref")).unwrap();
    let suite = MicroSuite::at(&root);
    assert_eq!(
        ids(&suite),
        [
            ("lv1_reads".to_string(), EntryKind::PeekCapture),
            ("ppu_test".to_string(), EntryKind::Microtest),
            ("spu_test".to_string(), EntryKind::Microtest),
        ]
    );
}

#[test]
fn the_walk_skips_the_support_directory_and_stops_at_an_entry() {
    let root = workspace();
    microtest(&root, "support/common/not_a_test");
    microtest(&root, "support/not_a_test_either");
    microtest(&root, "ppu/outer");
    microtest(&root, "ppu/outer/inner");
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
    let dir = microtest(&root, "ppu/probe");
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
    let dir = root.join(MICRO_DIR).join("lv1").join("lv1_reads");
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
fn the_workspace_suite_finds_every_manifest_in_a_subsystem_directory() {
    let suite = crate::micro_suite!();
    let subdirs = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|item| item.unwrap().path())
            .filter(|path| path.is_dir())
            .collect()
    };
    let manifests: std::collections::BTreeSet<PathBuf> = subdirs(suite.dir())
        .iter()
        .flat_map(|subsystem| subdirs(subsystem))
        .filter(|dir| dir.join(MANIFEST_FILE).is_file())
        .collect();
    // A family's cases share its directory, so the walk is compared by
    // directory: a count would let the cases cover a skipped microtest.
    let found: std::collections::BTreeSet<PathBuf> = suite
        .microtests()
        .unwrap()
        .into_iter()
        .map(|entry| entry.dir)
        .collect();
    assert!(
        !manifests.is_empty(),
        "the workspace suite holds microtests"
    );
    let skipped: Vec<&PathBuf> = manifests.difference(&found).collect();
    assert!(
        skipped.is_empty(),
        "the walk skipped these manifests two levels down: {skipped:?}"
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
fn a_lookup_finds_an_entry_in_a_subsystem_directory_and_skips_the_support_directory() {
    let root = workspace();
    let nested = microtest(&root, "spu/nested_probe");
    microtest(&root, "support/common/shadowed");
    microtest(&root, "support/shadowed");
    std::fs::write(
        root.join(MICRO_DIR).join(SUPPORT_DIR).join(MANIFEST_FILE),
        "",
    )
    .unwrap();
    let suite = MicroSuite::at(&root);
    assert_eq!(suite.test_dir("nested_probe").unwrap(), nested);
    assert!(matches!(
        suite.test_dir("shadowed"),
        Err(SuiteError::Unknown { id, .. }) if id == "shadowed"
    ));
    for id in ["common", "support"] {
        assert!(matches!(
            suite.test_dir(id),
            Err(SuiteError::Unknown { id: unknown, .. }) if unknown == id
        ));
    }
}

#[test]
fn a_file_where_a_capture_directory_belongs_is_refused() {
    let root = workspace();
    let dir = microtest(&root, "ppu/probe");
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
    microtest(&root, "spu/.hidden_probe");
    std::fs::write(root.join(MICRO_DIR).join(MANIFEST_FILE), "").unwrap();
    let suite = MicroSuite::at(&root);
    for id in [
        "",
        ".hidden_probe",
        "spu/nested_probe",
        "spu\\nested_probe",
        "..",
    ] {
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

#[test]
fn the_reference_and_the_profile_names_are_read_from_the_profiles_file() {
    let root = workspace();
    let suite = MicroSuite::at(&root);
    assert_eq!(suite.reference_profile().unwrap(), "fixture-ref");
    assert_eq!(suite.profile_names().unwrap(), ["fixture-ref"]);
}

#[test]
fn an_absent_profiles_file_is_refused_by_both_profile_reads() {
    let root = scratch();
    let suite = MicroSuite::at(&root);
    let expected = root.join(MICRO_DIR).join(CONSOLE_PROFILES_FILE);
    match suite.reference_profile() {
        Err(SuiteError::ProfilesIo { path, .. }) => assert_eq!(path, expected),
        other => panic!("expected ProfilesIo, got {other:?}"),
    }
    match suite.profile_names() {
        Err(SuiteError::ProfilesIo { path, .. }) => assert_eq!(path, expected),
        other => panic!("expected ProfilesIo, got {other:?}"),
    }
}

#[test]
fn a_plain_entry_has_its_directories_under_itself_and_its_whole_case_table() {
    let root = workspace();
    let dir = microtest(&root, "ppu/plain");
    std::fs::write(dir.join(CASES_FILE), "id\tx\nrow\t1\n").unwrap();
    let bare = microtest(&root, "ppu/bare");
    let suite = MicroSuite::at(&root);
    let entry = suite.entry("plain").unwrap();
    assert_eq!(entry.row, None);
    assert_eq!(entry.manifest_path(), dir.join(MANIFEST_FILE));
    assert_eq!(entry.build_dir(), dir.join(BUILD_DIR));
    assert_eq!(suite.build_dir("plain").unwrap(), dir.join(BUILD_DIR));
    assert_eq!(entry.capture_dir("p"), dir.join(CAPTURE_DIR).join("p"));
    assert_eq!(entry.peek_dir("p"), dir.join(PEEK_DIR).join("p"));
    assert_eq!(suite.case_table("plain").unwrap(), "id\tx\nrow\t1\n");
    match suite.case_table("bare") {
        Err(SuiteError::Io { path, .. }) => assert_eq!(path, bare.join(CASES_FILE)),
        other => panic!("expected Io, got {other:?}"),
    }
}
