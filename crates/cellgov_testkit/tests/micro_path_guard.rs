//! Convention guard: only the microtest resolver writes where a
//! microtest lives.
//!
//! `cellgov_micro_suite` maps a microtest ID to its
//! directory and an ID and a file name to that file in the reference
//! profile's capture. The guard refuses a Rust string literal anywhere
//! else that spells one of these:
//!
//! - the suite directory alone (`tests/micro` at the end of the
//!   literal), which a caller then joins an ID onto;
//! - the suite directory and then a subsystem directory, the support
//!   directory or a format placeholder;
//! - the suite directory and, at any depth below it, the ID of a real
//!   suite entry or the name of a family;
//! - the name of a tracked console profile.
//!
//! A synthetic path that a test passes as data, such as
//! `tests/micro/x/...`, names no real entry and stays. Comments are not
//! literals, so a doc comment that cites a capture keeps its path.

use std::fs;
use std::path::{Path, PathBuf};

use cellgov_micro_suite::{MicroSuite, MICRO_DIR, SUPPORT_DIR};
use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};

/// The files that may write the layout: the resolver and its tests.
const RESOLVER_FILES: &[&str] = &[
    "crates/cellgov_micro_suite/src/lib.rs",
    "crates/cellgov_micro_suite/src/tests/micro_suite_tests.rs",
];

/// This file, whose matcher tests spell refused literals.
const THIS_GUARD: &str = "crates/cellgov_testkit/tests/micro_path_guard.rs";

/// Floors on the populations the guard reads.
const MIN_SOURCES: usize = 500;
const MIN_ENTRIES: usize = 100;

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("testkit manifest dir is two levels under the workspace root")
        .to_path_buf()
}

fn rs_files_under(dir: &Path, out: &mut Vec<PathBuf>) {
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
            if path
                .file_name()
                .is_some_and(|n| n == "target" || n.to_string_lossy().starts_with('.'))
            {
                continue;
            }
            rs_files_under(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// Every Rust file under `crates/`, `apps/` and `bridges/`, tests
/// included, except the resolver's.
fn scanned_files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for group in ["crates", "apps", "bridges"] {
        rs_files_under(&root.join(group), &mut found);
    }
    found.retain(|f| {
        let rel = f
            .strip_prefix(root)
            .unwrap_or(f)
            .to_string_lossy()
            .replace('\\', "/");
        !RESOLVER_FILES.contains(&rel.as_str()) && rel != THIS_GUARD
    });
    found.sort();
    found
}

/// What the literals may not name.
struct Layout {
    /// The ID of every suite entry, and the name of every family.
    ids: Vec<String>,
    /// The name of every subsystem directory, and [`SUPPORT_DIR`].
    dirs: Vec<String>,
    /// The name of every tracked console profile.
    profiles: Vec<String>,
}

impl Layout {
    fn of_workspace(root: &Path) -> Self {
        let suite = MicroSuite::at(root);
        let mut ids: Vec<String> = Vec::new();
        let mut dirs = vec![SUPPORT_DIR.to_string()];
        for entry in suite.entries().unwrap_or_else(|e| panic!("{e}")) {
            let subsystem = entry
                .dir
                .parent()
                .and_then(Path::file_name)
                .map(|n| n.to_string_lossy().into_owned());
            dirs.extend(subsystem.filter(|name| !dirs.contains(name)));
            // A family case lives in its family's directory, so the
            // family's name is a layout name too.
            let family = entry
                .row
                .is_some()
                .then(|| {
                    entry
                        .dir
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                })
                .flatten();
            ids.extend(family.filter(|name| !ids.contains(name)));
            ids.push(entry.id);
        }
        let profiles = suite.profile_names().unwrap_or_else(|e| panic!("{e}"));
        Self {
            ids,
            dirs,
            profiles,
        }
    }

    /// The reason the guard refuses `text`, the inside of one string
    /// literal, or `None` when it accepts `text`.
    fn refusal(&self, text: &str) -> Option<String> {
        if let Some(profile) = self.profiles.iter().find(|p| names_word(text, p)) {
            return Some(format!("names the console profile {profile:?}"));
        }
        for (at, _) in text.match_indices(MICRO_DIR) {
            let rest = &text[at + MICRO_DIR.len()..];
            if rest.is_empty() || rest == "/" {
                return Some(format!("ends at the suite directory {MICRO_DIR}"));
            }
            let Some(rest) = rest.strip_prefix('/') else {
                continue;
            };
            if rest.starts_with('{') {
                return Some(format!(
                    "builds a path under {MICRO_DIR} from a placeholder"
                ));
            }
            let first = leading_name(rest);
            if self.dirs.iter().any(|d| d == first) {
                return Some(format!("names the suite directory {first:?}"));
            }
            if let Some(id) = self.entry_in_path(rest) {
                return Some(format!("names the suite entry {id:?}"));
            }
        }
        None
    }

    /// The first component of the path `rest` that is a suite entry's
    /// ID or a family's name. The path ends at the first component that
    /// holds a character other than a name character.
    fn entry_in_path<'a>(&self, rest: &'a str) -> Option<&'a str> {
        for segment in rest.split('/') {
            let name = leading_name(segment);
            if self.ids.iter().any(|id| id == name) {
                return Some(name);
            }
            if name.len() != segment.len() {
                break;
            }
        }
        None
    }
}

/// The name characters at the start of `text`.
fn leading_name(text: &str) -> &str {
    let end = text.find(|c: char| !is_name_char(c)).unwrap_or(text.len());
    &text[..end]
}

/// Whether `c` can be part of a microtest ID or a profile name.
fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// Whether `text` holds `word` with no name character on either side.
fn names_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(is_name_char) && !after.is_some_and(is_name_char)
    })
}

/// The inside of a string literal token, or `None` for any other
/// literal. Escapes stay as written; no layout name holds one.
fn string_body(token: &str) -> Option<&str> {
    let rest = token.strip_prefix('b').unwrap_or(token);
    let rest = rest.strip_prefix('c').unwrap_or(rest);
    if let Some(raw) = rest.strip_prefix('r') {
        let hashes = raw.len() - raw.trim_start_matches('#').len();
        let body = raw[hashes..].strip_prefix('"')?;
        return body.get(..body.len().checked_sub(hashes + 1)?);
    }
    rest.strip_prefix('"')?.strip_suffix('"')
}

/// Whether `group` is the `[doc = "..."]` that a doc comment becomes.
fn is_doc_attribute(group: &Group) -> bool {
    group.delimiter() == Delimiter::Bracket
        && matches!(group.stream().into_iter().next(), Some(TokenTree::Ident(i)) if i == "doc")
}

/// Each string literal in `source` with its line, outside comments.
fn string_literals(source: &str) -> Vec<(usize, String)> {
    fn walk(stream: TokenStream, out: &mut Vec<(usize, String)>) {
        for tt in stream {
            match tt {
                TokenTree::Literal(lit) => {
                    let token = lit.to_string();
                    if let Some(body) = string_body(&token) {
                        out.push((lit.span().start().line, body.to_string()));
                    }
                }
                TokenTree::Group(g) if !is_doc_attribute(&g) => walk(g.stream(), out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    let stream: TokenStream = source.parse().expect("source tokenizes");
    walk(stream, &mut out);
    out
}

fn sample() -> Layout {
    Layout {
        ids: vec!["ppu_probe".to_string(), "lv1_reads".to_string()],
        dirs: vec![
            "ppu".to_string(),
            "lv1".to_string(),
            SUPPORT_DIR.to_string(),
        ],
        profiles: vec!["fixture-ref".to_string()],
    }
}

#[test]
fn the_matcher_refuses_a_real_entry_the_bare_suite_and_a_profile() {
    let layout = sample();
    for refused in [
        "tests/micro/ppu_probe/ps3/x/cgov_frame.bin",
        "tests/micro/lv1_reads",
        "tests/micro/lv1/lv1_reads/peek",
        "tests/micro/support/common/cgov_out.h",
        "../../tests/micro/ppu",
        "../../tests/micro",
        "tests/micro/",
        "tests/micro/{name}/build",
        "ps3/fixture-ref/observation.json",
        "--profile fixture-ref",
    ] {
        assert!(layout.refusal(refused).is_some(), "{refused:?} is refused");
    }
}

#[test]
fn the_matcher_refuses_a_real_id_below_any_subsystem_name() {
    let layout = sample();
    for refused in [
        "tests/micro/x/lv1_reads",
        "tests/micro/lv9/ppu_probe/ps3/x/cgov_frame.bin",
        "tests/micro/a/b/lv1_reads/peek",
    ] {
        assert!(layout.refusal(refused).is_some(), "{refused:?} is refused");
    }
    for spared in [
        "tests/micro/x/lv1_reads_other",
        "tests/micro/x/y z/lv1_reads",
        "tests/micro/x lv1_reads",
    ] {
        assert_eq!(layout.refusal(spared), None, "{spared:?} is spared");
    }
}

#[test]
fn the_matcher_refuses_the_nested_path_of_every_real_entry() {
    let root = workspace_root();
    let layout = Layout::of_workspace(&root);
    let entries = MicroSuite::at(&root)
        .entries()
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(
        entries.len() >= MIN_ENTRIES,
        "only {} suite entries",
        entries.len()
    );
    for entry in &entries {
        let dir = entry
            .dir
            .strip_prefix(&root)
            .expect("an entry lies under the workspace root")
            .to_string_lossy()
            .replace('\\', "/");
        assert_eq!(
            dir.split('/').count(),
            4,
            "{dir} is not tests/micro/<subsystem>/<ID>"
        );
        for literal in [
            format!("{dir}/manifest.toml"),
            format!("../../{dir}/ps3/x/cgov_frame.bin"),
        ] {
            assert!(layout.refusal(&literal).is_some(), "{literal:?} is refused");
        }
    }
}

#[test]
fn the_matcher_spares_synthetic_paths_prose_and_longer_names() {
    let layout = sample();
    for spared in [
        "tests/micro/x/ps3/y",
        "tests/micro/ppu_probe_other/manifest.toml",
        "the probes under `tests/micro/` run it",
        "tests/micro/*/*/build.sh",
        "fixture-ref-cobra",
        "not-fixture-ref",
        "ppu_probe",
        "tests/micro/console_profiles.toml",
    ] {
        assert_eq!(layout.refusal(spared), None, "{spared:?} is spared");
    }
}

#[test]
fn the_literal_reader_skips_comments_and_reads_raw_and_byte_strings() {
    let source = "// \"tests/micro\"\n\
                  /// \"tests/micro\"\n\
                  const A: &str = \"plain\";\n\
                  const B: &str = r#\"raw \"q\"\"#;\n\
                  const C: &[u8] = b\"bytes\";\n\
                  const D: u32 = 7;\n\
                  fn f() { g(\"nested\", [\"deep\"]); }\n\
                  m! { \"braced\" }\n\
                  const E: &str = r\"zero\";\n";
    assert_eq!(
        string_literals(source),
        [
            (3, "plain".to_string()),
            (4, "raw \"q\"".to_string()),
            (5, "bytes".to_string()),
            (7, "nested".to_string()),
            (7, "deep".to_string()),
            (8, "braced".to_string()),
            (9, "zero".to_string()),
        ]
    );
}

#[test]
fn no_literal_outside_the_resolver_writes_the_microtest_layout() {
    let root = workspace_root();
    let layout = Layout::of_workspace(&root);
    assert!(
        layout.ids.len() >= MIN_ENTRIES,
        "gate went vacuous: only {} suite entries",
        layout.ids.len()
    );
    assert!(!layout.profiles.is_empty(), "gate went vacuous: no profile");
    let files = scanned_files(&root);
    assert!(
        files.len() >= MIN_SOURCES,
        "gate went vacuous: only {} source files",
        files.len()
    );
    let mut violations = Vec::new();
    for file in &files {
        let source = fs::read_to_string(file)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", file.display()));
        for (line, text) in string_literals(&source) {
            if let Some(reason) = layout.refusal(&text) {
                let shown = file.strip_prefix(&root).unwrap_or(file);
                violations.push(format!("  {}:{line}: {reason}\n", shown.display()));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "{} literal(s) write the microtest layout outside {}. Find the microtest or its \
         reference capture through cellgov_micro_suite (micro_suite!, \
         reference_capture!, microtest_dir!), and give a synthetic test a profile and an ID \
         that are not tracked:\n{}",
        violations.len(),
        RESOLVER_FILES[0],
        violations.concat()
    );
}
