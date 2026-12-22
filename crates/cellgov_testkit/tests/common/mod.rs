//! Workspace root, file walkers and readers that the guard binaries share.
//!
//! Each guard binary declares `mod common;` and uses only part of this
//! module, so the module allows dead code.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

#[allow(
    unused_imports,
    reason = "a guard that never reads the root still declares `mod common;`"
)]
pub use cellgov_testkit::paths::workspace_root;

/// Appends to `out` every file under `dir` that `want` accepts.
///
/// The walk skips these entries:
///
/// - a symlink, so that a link cannot take the walk out of the
///   workspace or into a cycle;
/// - a directory that [`is_skipped_dir`] accepts.
///
/// Every IO error panics with its path. A swallowed error shrinks the set
/// that the guard inspects, and an empty walk reports no violations.
pub fn files_under(dir: &Path, want: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
    let entries =
        fs::read_dir(dir).unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()));
    for entry in entries {
        let entry =
            entry.unwrap_or_else(|e| panic!("cannot read entry under {}: {e}", dir.display()));
        let path = entry.path();
        let kind = entry
            .file_type()
            .unwrap_or_else(|e| panic!("cannot stat {}: {e}", path.display()));
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            if is_skipped_dir(&path) {
                continue;
            }
            files_under(&path, want, out);
        } else if want(&path) {
            out.push(path);
        }
    }
}

/// Whether [`files_under`] skips the directory `path`.
///
/// It skips a directory whose name starts with `.`, and a `target`
/// directory beside a `Cargo.toml`, which is where cargo writes build
/// output. Any other `target` directory, such as a `src/target/` module,
/// is source, and the walk enters it.
pub fn is_skipped_dir(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return false;
    };
    if name.to_string_lossy().starts_with('.') {
        return true;
    }
    name == "target"
        && path
            .parent()
            .is_some_and(|p| p.join("Cargo.toml").is_file())
}

/// Appends to `out` every `.rs` file that [`files_under`] reaches from `dir`.
pub fn rs_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    files_under(dir, &|p| p.extension().is_some_and(|ext| ext == "rs"), out);
}

/// Whether `path` is test code: under a `tests/` directory or named
/// `*_tests.rs`.
///
/// `path` must be repo-relative. An absolute path reads the checkout's
/// own parent directories as workspace structure, so a clone under a
/// `tests` directory classifies every source file as test code.
pub fn is_test_file(path: &Path) -> bool {
    path.components()
        .any(|c| c.as_os_str().to_string_lossy() == "tests")
        || path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().ends_with("_tests.rs"))
}

pub fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// Every `.rs` file under the `crates`, `apps` and `bridges` groups of `root`.
pub fn workspace_rs_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for group in ["crates", "apps", "bridges"] {
        rs_files_under(&root.join(group), &mut files);
    }
    files
}

/// Asserts that `files` holds the guard binary `guard_file` of this
/// crate's `tests` directory.
///
/// The walk reaches nested `tests/` directories, so a missing guard
/// means a broken walk rather than a clean workspace.
pub fn assert_scan_contains_guard(root: &Path, files: &[PathBuf], guard_file: &str) {
    let me = root
        .join("crates")
        .join("cellgov_testkit")
        .join("tests")
        .join(guard_file);
    assert!(
        files.contains(&me),
        "the scan did not reach {}; {} files were collected",
        me.display(),
        files.len()
    );
}

/// The guards whose own subject is a rule over source text. Each one
/// spells out the shapes it rejects, so the rule it defines does not
/// apply to it.
pub fn defines_a_rule(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().ends_with("_guard.rs"))
}

/// Shipped Rust plus the public documents:
/// - `README.md`;
/// - `docs/`, without its `dev/` subtree, which git does not track;
/// - each `README.md` at any depth in the microtest directory.
///
/// The Rust leaves out each guard that [`defines_a_rule`] names.
pub fn public_text_files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let rust = |p: &Path| p.extension().is_some_and(|e| e == "rs") && !defines_a_rule(p);
    for group in ["crates", "apps", "bridges"] {
        files_under(&root.join(group), &rust, &mut found);
    }
    let markdown = |p: &Path| p.extension().is_some_and(|e| e == "md");
    let docs = root.join("docs");
    let entries =
        fs::read_dir(&docs).unwrap_or_else(|e| panic!("cannot read {}: {e}", docs.display()));
    for entry in entries {
        let path = entry
            .unwrap_or_else(|e| panic!("cannot read entry under {}: {e}", docs.display()))
            .path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "dev") {
                continue;
            }
            files_under(&path, &markdown, &mut found);
        } else if markdown(&path) {
            found.push(path);
        }
    }
    found.extend(micro_readmes(&root.join(cellgov_micro_suite::MICRO_DIR)));
    found.push(root.join("README.md"));
    found
}

/// Every `README.md` under `micro`: the suite's own, each subsystem
/// directory's, each support directory's and each entry's.
pub fn micro_readmes(micro: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let readme = |p: &Path| p.file_name().is_some_and(|n| n == "README.md");
    files_under(micro, &readme, &mut found);
    found.sort();
    found
}
