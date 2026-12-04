use std::path::Path;

use super::*;

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("apps/cellgov_cli has a workspace root two levels up")
}

const REGENERATE: &str =
    "regenerate with:\n  cargo run --release -p cellgov_cli -- dev ppu-coverage-gen";

#[test]
fn committed_ppu_coverage_doc_matches_generator() {
    let root = repo_root();
    let rendered = render(root, Path::new("docs/ppu_census.json")).expect("render the table");
    let path = root.join("docs/ppu_coverage.md");
    let committed = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("read {}: {e}; {REGENERATE}", path.display()));
    assert_eq!(
        committed.replace("\r\n", "\n"),
        rendered,
        "{} is stale; {REGENERATE}",
        path.display()
    );
}

#[test]
fn a_root_with_no_microtest_suite_is_a_read_error_not_an_empty_table() {
    let root = repo_root().join("apps/cellgov_cli/src/cli/tests/no_such_root");
    let suite = MicroSuite::at(&root);
    match captured_case_words(&suite) {
        Err(PpuCoverageGenError::Suite(SuiteError::Io { path, .. })) => {
            assert_eq!(path, suite.dir());
        }
        other => panic!("expected a read error naming the suite, got {other:?}"),
    }
}

#[test]
fn a_file_where_a_family_case_capture_directory_belongs_is_an_error_not_no_capture() {
    let dir = cellgov_testkit::scratch::scratch();
    let profile = dir.join("ps3").join("fixture-ref");
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::write(profile.join("ppu_fam_one"), "").unwrap();
    let entry = SuiteEntry {
        id: "ppu_fam_one".to_string(),
        dir: dir.to_path_buf(),
        kind: cellgov_compare::micro_suite::EntryKind::Microtest,
        row: Some("one".to_string()),
    };
    match has_capture(&entry) {
        Err(PpuCoverageGenError::Capture(HardwareCaptureError::LooseFile(path))) => {
            assert_eq!(path, profile.join("ppu_fam_one"));
        }
        other => panic!("expected a loose-file error, got {other:?}"),
    }
}

#[test]
fn the_captured_probe_tables_are_read() {
    let words = captured_case_words(&MicroSuite::at(repo_root())).expect("read the probes");
    assert!(words.len() > 1000, "{} captured cases", words.len());
}
