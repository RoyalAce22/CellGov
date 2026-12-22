//! Checks the committed facts archive and regenerates its derived files on request.
//! Run the command in [`cellgov_facts_archive::REGENERATE`] to regenerate those files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use cellgov_facts_archive::{
    self as archive, FactTables, TableTexts, TagKind, EVIDENCE, FACT, FACT_CITATION, FACT_TAG,
    GATE, REGENERATE, ROW_GATE, SCHEMA_VERSION, STATUSES, TAG, TAG_KINDS,
};
use cellgov_lv1_archive::HYPERCALL;
use cellgov_lv2_archive::{self as lv2_archive, OwnerClass, FIRMWARE, PRESENCE};

const README_TEMPLATE: &str = include_str!("templates/README.md.template");

fn reference_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/reference")
        .join(name)
}

fn archive_dir() -> PathBuf {
    reference_dir("facts")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| {
        panic!(
            "read {}: {e}; regenerate with:\n  {REGENERATE}",
            path.display()
        )
    })
}

fn committed_tables() -> FactTables {
    let dir = archive_dir();
    let firmware = read(&reference_dir("lv2").join(FIRMWARE.file()));
    let tag = read(&dir.join(TAG.file()));
    let fact = read(&dir.join(FACT.file()));
    let fact_citation = read(&dir.join(FACT_CITATION.file()));
    let fact_tag = read(&dir.join(FACT_TAG.file()));
    archive::read_tables(&TableTexts {
        firmware: &firmware,
        tag: &tag,
        fact: &fact,
        fact_citation: &fact_citation,
        fact_tag: &fact_tag,
    })
    .unwrap_or_else(|e| panic!("{e}"))
}

/// The names of the LV1 archive's `hypercall.tsv`.
fn hypercall_names() -> BTreeSet<String> {
    let text = read(&reference_dir("lv1").join(HYPERCALL.file()));
    let table = lv2_archive::parse(&HYPERCALL, &text).unwrap_or_else(|e| panic!("{e}"));
    let name = HYPERCALL
        .columns
        .iter()
        .position(|column| column.name == "name")
        .expect("hypercall.tsv has a name column");
    table
        .rows
        .iter()
        .map(|row| row[name].clone())
        .filter(|cell| cell != lv2_archive::NONE)
        .collect()
}

/// The syscall numbers of the LV2 archive's `presence.tsv`.
fn syscall_numbers() -> BTreeSet<u64> {
    let text = read(&reference_dir("lv2").join(PRESENCE.file()));
    let table = lv2_archive::parse(&PRESENCE, &text).unwrap_or_else(|e| panic!("{e}"));
    table
        .rows
        .iter()
        .map(|row| row[0].parse().expect("presence.ordinal is an integer"))
        .collect()
}

fn fill(template: &str, subs: &[(&str, String)]) -> String {
    let mut out = template.to_string();
    for (key, value) in subs {
        let placeholder = format!("{{{{{key}}}}}");
        assert!(
            out.contains(&placeholder),
            "the template has no {placeholder}"
        );
        out = out.replace(&placeholder, value);
    }
    assert!(
        !out.contains("{{"),
        "the template has a placeholder nothing fills: {out}"
    );
    out
}

/// Formats labels for the README. For example, three labels render as
/// `` `a`, `b` and `c` ``.
fn label_list(labels: &[&str]) -> String {
    let spans: Vec<String> = labels.iter().map(|label| format!("`{label}`")).collect();
    match &spans[..] {
        [] => String::new(),
        [only] => only.clone(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

fn readme() -> String {
    let manifest_rows: Vec<String> = archive::manifest()
        .iter()
        .map(|row| {
            let regenerate = match row.regenerate {
                Some(command) => format!("`{command}`"),
                None => "written by hand".to_string(),
            };
            format!(
                "| `{}` | {} | {} | `{}` |",
                row.file,
                row.owner.label(),
                regenerate,
                row.gate
            )
        })
        .collect();
    let owner_rows: Vec<String> = OwnerClass::ALL
        .iter()
        .map(|c| format!("| {} | {} |", c.label(), c.meaning()))
        .collect();
    fill(
        README_TEMPLATE,
        &[
            ("row_gate", ROW_GATE.to_string()),
            ("gate", GATE.to_string()),
            ("regenerate", REGENERATE.to_string()),
            ("evidence", label_list(EVIDENCE)),
            ("statuses", label_list(STATUSES)),
            ("tag_kinds", label_list(TAG_KINDS)),
            ("sqlite_version", lv2_archive::SQLITE_VERSION.to_string()),
            ("shared_table_dir", archive::SHARED_TABLE_DIR.to_string()),
            ("schema_version", SCHEMA_VERSION.to_string()),
            ("manifest_rows", manifest_rows.join("\n")),
            ("owner_rows", owner_rows.join("\n")),
        ],
    )
}

fn rendered() -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    files.insert("README.md".to_string(), readme());
    files.insert("sql/schema.sql".to_string(), archive::schema_sql());
    files.insert("sql/build.sql".to_string(), archive::build_sql());
    let names: Vec<&String> = files.keys().collect();
    let generated: Vec<String> = archive::manifest()
        .into_iter()
        .filter(|row| row.regenerate == Some(REGENERATE))
        .map(|row| row.file)
        .collect();
    assert_eq!(
        names,
        generated.iter().collect::<Vec<_>>(),
        "the generator and the manifest name different generated files"
    );
    files
}

/// Ignores changes to Markdown table padding so that column alignment cannot trigger drift.
fn normalize_markdown(text: &str) -> String {
    let mut out = String::new();
    for line in text.replace("\r\n", "\n").lines() {
        let line = line.trim_end();
        if line.starts_with('|') && line.ends_with('|') {
            let cells: Vec<String> = line
                .trim_matches('|')
                .split('|')
                .map(|c| {
                    let c = c.trim();
                    if c.len() >= 3 && c.chars().all(|ch| ch == '-' || ch == ':') {
                        format!(
                            "{}---{}",
                            if c.starts_with(':') { ":" } else { "" },
                            if c.ends_with(':') { ":" } else { "" }
                        )
                    } else {
                        c.to_string()
                    }
                })
                .collect();
            out.push_str(&format!("| {} |\n", cells.join(" | ")));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[test]
fn committed_archive_matches_generator() {
    let dir = archive_dir();
    if cellgov_testkit::regenerate::asked() {
        for (name, text) in rendered() {
            let path = dir.join(name);
            let parent = path
                .parent()
                .expect("archive output has a parent directory");
            std::fs::create_dir_all(parent)
                .unwrap_or_else(|e| panic!("create {}: {e}", parent.display()));
            cellgov_testkit::regenerate::write_if_asked(&path, text);
        }
        return;
    }
    let mut stale = Vec::new();
    for (name, text) in rendered() {
        let committed = read(&dir.join(&name));
        let same = if name.ends_with(".md") {
            normalize_markdown(&committed) == normalize_markdown(&text)
        } else {
            committed == text
        };
        if !same {
            stale.push(name);
        }
    }
    assert!(
        stale.is_empty(),
        "docs/reference/facts/ is stale in {stale:?}; regenerate with:\n  {REGENERATE}"
    );
}

/// Identifies the database and its SQLite sidecar files, which the archive manifest excludes.
fn is_built_database(name: &str) -> bool {
    [".db", ".db-journal", ".db-wal", ".db-shm"]
        .iter()
        .any(|suffix| name.ends_with(suffix))
}

fn archive_paths(root: &Path, directory: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for entry in std::fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("read {}: {error}", directory.display()))
    {
        let entry = entry.unwrap_or_else(|error| panic!("read entry: {error}"));
        let path = entry.path();
        if path.is_dir() {
            paths.extend(archive_paths(root, &path));
            continue;
        }
        let relative = path
            .strip_prefix(root)
            .expect("archive entry is below its root");
        if !relative.to_str().is_some_and(is_built_database) {
            paths.push(relative.to_path_buf());
        }
    }
    paths
}

#[test]
fn the_archive_directory_holds_only_the_manifest() {
    let dir = archive_dir();
    let mut present = archive_paths(&dir, &dir);
    present.sort();
    let mut expected: Vec<PathBuf> = archive::files().into_iter().map(PathBuf::from).collect();
    expected.sort();
    assert_eq!(
        present, expected,
        "docs/reference/facts/ holds a file that is not in the manifest of \
         cellgov_facts_archive; a fact is a table row, never a page"
    );
}

#[test]
fn committed_tables_keep_the_row_rules() {
    let tables = committed_tables();
    assert!(!tables.facts.is_empty(), "fact.tsv holds no row");
    assert!(
        !tables.citations.is_empty(),
        "fact_citation.tsv holds no row"
    );
    assert!(!tables.fact_tags.is_empty(), "fact_tag.tsv holds no row");
    let archive_tags = tables
        .tags
        .iter()
        .filter(|row| matches!(row.tag.kind, TagKind::Hypercall | TagKind::Syscall))
        .count();
    assert!(archive_tags > 0, "tag.tsv holds no hcall: or syscall: tag");
    archive::check_archive_tags(&tables.tags, &hypercall_names(), &syscall_numbers())
        .unwrap_or_else(|e| panic!("{e}"));
}
