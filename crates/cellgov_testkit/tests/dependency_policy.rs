//! The workspace excludes error frameworks and confines SQLite to the reference database.
//!
//! Every error type in the workspace is a local `thiserror` type. A
//! crate that offers an opaque error, a report type, or a context
//! macro pulls the workspace toward one universal error, which the
//! per-crate contract rules out. The lock file is the whole graph, so
//! a transitive pull-in fails here the same as a direct one.

mod common;

use common::workspace_root;
use std::fs;

/// Crates the graph may not contain, at any depth.
const DENIED: &[&str] = &[
    "anyhow",
    "eyre",
    "color-eyre",
    "snafu",
    "error-stack",
    "fehler",
    "failure",
];

/// The one error-derive crate the workspace uses; its presence proves
/// the lock parser recognises package names.
const EXPECTED: &str = "thiserror";

/// Floor on the packages parsed. The graph is well past this; a
/// collapse below it means the parser stopped recognising entries.
const MIN_PACKAGES: usize = 50;

/// Package names and direct dependencies in the workspace lock file.
fn packages(lock: &str) -> impl Iterator<Item = (&str, Vec<&str>)> {
    lock.split("[[package]]").skip(1).map(|entry| {
        let mut lines = entry.lines().map(str::trim);
        let name = lines
            .find_map(|line| line.strip_prefix("name = \"")?.strip_suffix('"'))
            .expect("package name in Cargo.lock");
        let dependencies = lines
            .skip_while(|line| *line != "dependencies = [")
            .skip(1)
            .take_while(|line| *line != "]")
            .map(|line| {
                line.trim_matches(['"', ','])
                    .split_whitespace()
                    .next()
                    .expect("dependency name in Cargo.lock")
            })
            .collect();
        (name, dependencies)
    })
}

#[test]
fn the_lock_parser_distinguishes_package_names_and_dependencies() {
    let lock = "version = 4\n\n[[package]]\nname = \"a\"\nversion = \"1.0.0\"\n\n[[package]]\nname = \"b\"\nversion = \"2.0.0\"\ndependencies = [\n \"a\",\n]\n\n[metadata]\nname = \"not-a-package\"\n";
    assert_eq!(
        packages(lock).collect::<Vec<_>>(),
        [("a", vec![]), ("b", vec!["a"])]
    );
}

#[test]
fn the_dependency_graph_excludes_error_frameworks_and_isolates_sqlite() {
    let lock = workspace_root().join("Cargo.lock");
    let text =
        fs::read_to_string(&lock).unwrap_or_else(|e| panic!("cannot read {}: {e}", lock.display()));
    let graph: Vec<_> = packages(&text).collect();
    let names: Vec<_> = graph.iter().map(|(name, _)| *name).collect();
    for (dependency, owner) in [
        ("cellgov_ref_db", "cellgov_cli"),
        ("libsqlite3-sys", "rusqlite"),
        ("rusqlite", "cellgov_ref_db"),
        ("sqlite-wasm-rs", "rusqlite"),
    ] {
        assert!(names.contains(&dependency));
        let consumers: Vec<_> = graph
            .iter()
            .filter_map(|(name, deps)| deps.contains(&dependency).then_some(*name))
            .collect();
        if dependency != "cellgov_ref_db" || !consumers.is_empty() {
            assert_eq!(consumers, [owner], "consumers of {dependency}");
        }
    }
    assert!(
        names.len() >= MIN_PACKAGES,
        "gate went vacuous: only {} package(s) parsed from Cargo.lock",
        names.len()
    );
    assert!(
        names.contains(&EXPECTED),
        "{EXPECTED} is missing from Cargo.lock, so the parser is not reading the graph"
    );
    let present: Vec<_> = names
        .iter()
        .copied()
        .filter(|n| DENIED.contains(n))
        .collect();
    assert!(
        present.is_empty(),
        "an error-handling framework reached the dependency graph: {present:?}. Every error \
         type is a local thiserror type; remove the dependency that pulls it in"
    );
}
