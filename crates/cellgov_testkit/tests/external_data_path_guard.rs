//! Convention guards on which trees a source file may name.
//!
//! No source reads an RPCS3 install tree. CellGov tests read these inputs:
//!
//! - `cellgov firmware install` writes firmware into `dev_flash`.
//! - `cellgov title install` writes titles.
//! - Committed data under `tests/fixtures/` holds what RPCS3 alone
//!   can answer.
//!
//! The RPCS3 *source* checkout is a different directory and stays
//! allowed.
//!
//! No test names a tree git does not track. A test that reads an
//! operator-owned or built tree cannot run on a fresh clone. The
//! external-data cargo features declare that dependency at the build level.
//! This guard covers the other half, where a path string reaches a
//! tree nobody else has. It reads the tree list from `.gitignore`, so
//! it covers a new ignored tree the day someone adds it.

mod common;

use common::{assert_scan_contains_guard, is_test_file, workspace_root, workspace_rs_files};
use std::fs;
use std::path::{Path, PathBuf};

/// Assembled at run time so this file does not itself contain the
/// banned needle and can be scanned like every other source.
fn banned_prefix() -> String {
    ["tools", "rpcs3"].join("/")
}

/// Suffix that makes the RPCS3 source checkout a directory of its own
/// beside the install tree.
const SOURCE_CHECKOUT_SUFFIX: &str = "-src";

/// Fold a line to one spelling: ASCII-lowercase, backslash separators
/// to forward slashes, runs of separators to one, and `/./` to `/`.
///
/// Without it a Windows-style, uppercase, doubled-separator, or
/// dot-component spelling of the same tree slips past a plain
/// substring test.
fn normalize(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for ch in line.chars() {
        let ch = if ch == '\\' {
            '/'
        } else {
            ch.to_ascii_lowercase()
        };
        if ch == '/' {
            if out.ends_with('/') {
                continue;
            }
            if out.ends_with("/.") {
                out.pop();
                continue;
            }
        }
        out.push(ch);
    }
    out
}

/// Whether `line` names the install tree, as a whole path component.
///
/// A trailing separator is not required -- a bare prefix reaches the
/// same tree through one `join` -- but the character after the prefix
/// must not be a name character, or every sibling directory that
/// merely starts with the same letters gets flagged too. The sibling
/// that matters is [`SOURCE_CHECKOUT_SUFFIX`].
fn names_install_tree(line: &str, needle: &str) -> bool {
    let normalized = normalize(line);
    normalized.match_indices(needle).any(|(at, _)| {
        normalized[at + needle.len()..]
            .chars()
            .next()
            .is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
    })
}

/// A directory tree `.gitignore` excludes.
struct IgnoredTree {
    name: String,
    /// A separator anywhere but the end of the rule pins it to the
    /// repo root. `/keys/` and `docs/dev/` each name one directory
    /// there; `vfs/.cellgov/keys` is a different tree that ends in
    /// the same component.
    anchored: bool,
}

/// Whether `line` names `tree`, at both edges.
///
/// Both edges must read as path context -- a separator, a quote, or
/// the end of the line -- and one edge must be a separator. The
/// leading edge rejects a sibling that ends the same way:
/// `tests/micro/.scratch/` is not the ignored `scratch`, and
/// `subkeys/` is not `keys`.
///
/// An anchored tree adds one condition: the match starts the path,
/// either at the opening quote or after the `../` run that a
/// crate-relative path walks back to the workspace root with.
fn names_tree(line: &str, tree: &IgnoredTree) -> bool {
    // A backtick marks rustdoc code and does not delimit a path: `a
    // `scratch` region` names a memory region, not the ignored tree.
    let path_context = |c: char| matches!(c, '/' | '"' | '\'');
    let normalized = normalize(line);
    normalized.match_indices(&tree.name).any(|(at, _)| {
        let before = normalized[..at].chars().next_back();
        let after = normalized[at + tree.name.len()..].chars().next();
        let edges = before.is_none_or(path_context) && after.is_none_or(path_context);
        // A path INTO the tree carries a separator on one side. Without
        // this, any quoted word equal to a tree name is a hit:
        // "target" is a thread name and "scratch" a memory region.
        let is_a_path = before == Some('/') || after == Some('/');
        // An anchored rule reaches only the repo root, and
        // `"../../keys/vault.toml"` reaches it as surely as
        // `"keys/vault.toml"` does. A rule that rejects every match
        // with a separator in front drops the spelling this workspace
        // uses to leave a crate directory.
        let rooted = !tree.anchored
            || normalized[..at]
                .trim_end_matches(['.', '/'])
                .chars()
                .next_back()
                .is_none_or(|c| c == '"' || c == '\'');
        edges && is_a_path && rooted
    })
}

/// Directory trees `.gitignore` excludes.
///
/// The parse skips glob lines and any entry whose last component
/// looks like a filename. That skip drops `tests/micro/**/build/`;
/// the microtest features declare that tree instead. `vendor/`
/// and `third_party/` are not in this repo's `.gitignore` -- they are
/// the directories a contributor would use for a vendored dependency.
///
/// # Panics
///
/// Panics when `.gitignore` yields no tree, which leaves the caller
/// with the two conventional names alone.
fn ignored_trees(root: &Path) -> Vec<IgnoredTree> {
    let text = fs::read_to_string(root.join(".gitignore")).expect("the repo tracks a .gitignore");
    let mut trees: Vec<IgnoredTree> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        if line.contains('*') || line.contains('?') {
            continue;
        }
        let had_separator = line.ends_with('/');
        // A separator at the start or in the middle of a rule makes it
        // relative to the `.gitignore`'s own directory. Only a rule
        // whose sole separator is the trailing one matches at any
        // depth. `git check-ignore -v --no-index docs/dev/x sub/docs/dev/x`
        // names the `docs/dev/` rule for the first path and nothing for
        // the second.
        let anchored = line.starts_with('/') || line.trim_end_matches('/').contains('/');
        let entry = line.trim_start_matches('/').trim_end_matches('/');
        if entry.is_empty() {
            continue;
        }
        // `keys.toml` and `CLAUDE.local.md` are files. A dotted final
        // component with no trailing separator is one of those, while
        // `.venv/` and `.claude/` declare themselves with the slash.
        let dotted = entry.rsplit('/').next().is_some_and(|c| c.contains('.'));
        if dotted && !had_separator {
            continue;
        }
        trees.push(IgnoredTree {
            name: normalize(entry),
            anchored,
        });
    }
    assert!(
        !trees.is_empty(),
        "no directory tree parsed from {}",
        root.join(".gitignore").display()
    );
    for conventional in ["vendor", "third_party"] {
        trees.push(IgnoredTree {
            name: conventional.to_string(),
            anchored: false,
        });
    }
    trees.sort_by(|a, b| (&a.name, a.anchored).cmp(&(&b.name, b.anchored)));
    trees.dedup_by(|a, b| a.name == b.name && a.anchored == b.anchored);
    trees
}

/// The guards whose own subject is the tree boundary.
///
/// Each guard names the trees it polices, so the rule it defines does
/// not apply to it.
fn defines_the_boundary(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|n| n.to_string_lossy().ends_with("_guard.rs"))
}

/// The external-data features, read from `EXTERNAL_DATA_FEATURES` in `.github/ci.env`.
///
/// CI type-checks exactly that list, so this guard reads it there and
/// cannot drift from the workflow. Entries arrive as `crate/feature`;
/// only the feature half appears in a `cfg`.
fn external_data_features(root: &Path) -> Vec<String> {
    let ci_env = root.join(".github").join("ci.env");
    let text = fs::read_to_string(&ci_env)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", ci_env.display()));
    let features = parse_external_data_features(&text);
    assert!(
        !features.is_empty(),
        "no external-data features parsed from {}",
        ci_env.display()
    );
    features
}

/// The feature halves of the double-quoted `EXTERNAL_DATA_FEATURES` value in `ci.env` text.
///
/// The value may run over several lines. The function drops the
/// whitespace in it, as the scripts that source the file do.
///
/// # Panics
///
/// Panics when the text assigns the key more than once. The scripts
/// source the file with bash, which keeps the last assignment and
/// appends on `+=`, while this function reads the first.
fn parse_external_data_features(text: &str) -> Vec<String> {
    let assignments = text
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter(|l| l.contains("EXTERNAL_DATA_FEATURES=") || l.contains("EXTERNAL_DATA_FEATURES+="))
        .count();
    assert!(
        assignments <= 1,
        "ci.env assigns EXTERNAL_DATA_FEATURES {assignments} times, and once is the limit: \
         the scripts that source it use the last assignment and this guard reads the first"
    );
    let start = text
        .lines()
        .position(|l| l.starts_with("EXTERNAL_DATA_FEATURES=\""))
        .expect("ci.env assigns EXTERNAL_DATA_FEATURES=\"...\" at the start of a line");
    let value = text.lines().skip(start).collect::<Vec<_>>().join("\n");
    let list = value
        .split_once('"')
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(list, _)| list)
        .expect("the EXTERNAL_DATA_FEATURES value in ci.env closes its double quotes");
    let list: String = list.chars().filter(|c| !c.is_whitespace()).collect();
    list.split(',')
        .filter_map(|entry| entry.split_once('/'))
        .map(|(_, feature)| feature.to_string())
        .filter(|f| !f.is_empty())
        .collect()
}

/// Whether the file declares an external-data feature in a `cfg`.
///
/// A cargo feature is how a suite declares local external data, so that
/// declaration exempts the file from this guard.
fn declares_an_external_data_feature(source: &str, features: &[String]) -> bool {
    features
        .iter()
        .any(|f| source.contains(&format!("feature = \"{f}\"")))
}

/// Integration-test target names that a `Cargo.toml` gates behind an
/// external-data feature via `required-features`.
///
/// The manifest gate and the in-source `cfg` say the same thing. A
/// target that uses one carries no trace of the other, so this guard
/// reads both. `apps/<crate>/tests/<name>.rs` is the target `<name>`.
fn manifest_gated_targets(manifest: &Path, features: &[String]) -> Vec<String> {
    let Ok(text) = fs::read_to_string(manifest) else {
        return Vec::new();
    };
    let mut gated = Vec::new();
    for block in text.split("[[test]]").skip(1) {
        let block = block.split("\n[").next().unwrap_or(block);
        let field = |key: &str| {
            block
                .lines()
                .find_map(|l| l.trim().strip_prefix(key)?.split_once('='))
                .map(|(_, v)| v.trim().to_string())
        };
        let (Some(name), Some(required)) = (field("name"), field("required-features")) else {
            continue;
        };
        if features.iter().any(|f| required.contains(f.as_str())) {
            gated.push(name.trim_matches('"').to_string());
        }
    }
    gated
}

/// Whether `file` is an integration-test target its own crate gates
/// behind an external-data feature.
fn manifest_gates(root: &Path, file: &Path, features: &[String]) -> bool {
    let Ok(relative) = file.strip_prefix(root) else {
        return false;
    };
    let parts: Vec<String> = relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    // apps/<crate>/tests/<name>.rs -- anything deeper is a helper
    // module, which carries no target name of its own.
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let [group, krate, "tests", file_name] = parts.as_slice() else {
        return false;
    };
    let Some(target) = file_name.strip_suffix(".rs") else {
        return false;
    };
    let manifest = root.join(group).join(krate).join("Cargo.toml");
    manifest_gated_targets(&manifest, features)
        .iter()
        .any(|t| t == target)
}

/// Spellings are assembled, never written literally: a literal would
/// make this file a violation of the guard it defines.
#[test]
fn matcher_catches_every_spelling_of_the_install_tree() {
    let needle = banned_prefix();
    let install = ["tools", "rpcs3"].join("/");
    for spelling in [
        install.clone(),
        install.clone() + "/dev_hdd0/game",
        install.to_uppercase(),
        ["tools", "rpcs3", ""].join("\\"),
        ["tools", "", "rpcs3"].join("/"),
        ["tools", ".", "rpcs3"].join("/"),
    ] {
        assert!(
            names_install_tree(&format!("    let p = \"../../{spelling}\";"), &needle),
            "spelling {spelling:?} slipped past the matcher"
        );
    }
}

#[test]
fn matcher_leaves_the_source_checkout_alone() {
    let needle = banned_prefix();
    let checkout = ["tools", "rpcs3"].join("/") + SOURCE_CHECKOUT_SUFFIX;
    for spelling in [
        checkout.clone(),
        checkout.clone() + "/rpcs3/Emu/Cell",
        checkout.to_uppercase(),
        ["tools", "rpcs3-src", "build-msvc"].join("\\"),
        ["tools", "", "rpcs3-src"].join("/"),
    ] {
        assert!(
            !names_install_tree(&format!("//! see {spelling}"), &needle),
            "the source checkout {spelling:?} was flagged as an install tree"
        );
    }
}

#[test]
fn matcher_leaves_siblings_that_merely_share_the_prefix_alone() {
    let needle = banned_prefix();
    let base = ["tools", "rpcs3"].join("/");
    for tail in ["src", "-source", "_src", "-patch", "-"] {
        let spelling = base.clone() + tail;
        assert!(
            !names_install_tree(&format!("//! see {spelling}"), &needle),
            "{spelling:?} is not the install tree but was flagged"
        );
    }
}

#[test]
fn the_scan_set_contains_this_guard() {
    let root = workspace_root();
    let files = workspace_rs_files(root);
    assert_scan_contains_guard(root, &files, "external_data_path_guard.rs");
}

#[test]
fn no_source_reads_an_rpcs3_install_tree() {
    let needle = banned_prefix();

    let files = workspace_rs_files(workspace_root());
    assert!(
        !files.is_empty(),
        "no .rs files found under crates/apps/bridges"
    );

    let mut violations = Vec::new();
    for file in &files {
        let source = fs::read_to_string(file)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", file.display()));
        for (n, line) in source.lines().enumerate() {
            if names_install_tree(line, &needle) {
                violations.push((file.clone(), n + 1));
            }
        }
    }
    violations.sort();

    let mut report = String::new();
    for (file, line) in &violations {
        report.push_str(&format!("  {}:{line}\n", file.display()));
    }
    assert!(
        violations.is_empty(),
        "sources naming an RPCS3 install tree. CellGov tests use vfs/ \
         (from the cellgov install commands) plus committed data under \
         tests/fixtures/; an RPCS3 install is one operator's machine \
         state, not a fixture location. Bridge tooling may name the \
         operator-owned, gitignored RPCS3 source checkout under \
         tools/rpcs3-src/, but no test treats it as a fixture:\n{report}"
    );
}

#[test]
fn gitignore_yields_the_trees_and_not_the_file_rules() {
    let trees = ignored_trees(workspace_root());
    let names: Vec<&str> = trees.iter().map(|t| t.name.as_str()).collect();
    for expected in ["tools", "vfs", "scripts", "vendor", "docs/dev"] {
        assert!(
            names.contains(&expected),
            "{expected} is missing from the tree list: {names:?}"
        );
    }
    for glob_or_file in ["keys.toml", "*.htrc", "claude.local.md"] {
        assert!(
            !names.iter().any(|t| t.contains(glob_or_file)),
            "{glob_or_file} is a file rule and is not a tree"
        );
    }
    // `/keys/` carries the leading slash; `vfs/` does not.
    let anchored = |name: &str| {
        trees
            .iter()
            .find(|t| t.name == name)
            .is_some_and(|t| t.anchored)
    };
    assert!(anchored("keys"), "the /keys/ rule reads as repo-root only");
    assert!(!anchored("vfs"), "the vfs/ rule matches at any depth");
    assert!(
        anchored("docs/dev"),
        "an inner separator anchors a rule the way a leading one does"
    );
}

#[test]
fn the_tree_matcher_respects_component_boundaries() {
    let scratch = &IgnoredTree {
        name: "scratch".to_string(),
        anchored: false,
    };
    for named in ["\"scratch/a\"", "\"../../scratch\"", "\"/scratch\""] {
        assert!(
            names_tree(&format!("  let p = {named};"), scratch),
            "{named} names the tree but was missed"
        );
    }
    for sibling in [".scratch/", "sub-scratch/", "my_scratch/", "prescratch/"] {
        assert!(
            !names_tree(&format!("  let p = \"tests/{sibling}\";"), scratch),
            "{sibling} is not the ignored tree but was flagged"
        );
    }
    // Several trees are also ordinary words, which is why prose
    // context does not count as path context.
    for prose in [
        "// scratch that idea",
        "/// a scratch buffer",
        "  reject(&args, \"a manifest.toml scratch\")",
        "/// plus a `scratch` region with one more run",
        "            name: \"scratch\".into(),",
    ] {
        assert!(
            !names_tree(prose, scratch),
            "{prose:?} is prose, not a path"
        );
    }
}

#[test]
fn an_anchored_tree_matches_at_the_repo_root_and_nowhere_below_it() {
    let keys = &IgnoredTree {
        name: "keys".to_string(),
        anchored: true,
    };
    for rooted in [
        "\"keys/vault.toml\"",
        "join(\"keys/\")",
        "\"../../keys/vault.toml\"",
        "\"./keys/\"",
        "\"../keys\"",
    ] {
        assert!(
            names_tree(&format!("  let p = {rooted};"), keys),
            "{rooted} names the repo-root tree but was missed"
        );
    }
    for elsewhere in [
        "\".cellgov/keys\"",
        "\"d:/elsewhere/keys\"",
        "\"data/keys\"",
    ] {
        assert!(
            !names_tree(&format!("  let p = {elsewhere};"), keys),
            "{elsewhere} is a different directory that ends the same way"
        );
    }
}

#[test]
fn a_crate_relative_walk_to_the_root_still_names_an_anchored_tree() {
    let hello = &IgnoredTree {
        name: "tests/micro/hello_world".to_string(),
        anchored: true,
    };
    assert!(names_tree(
        "    let elf = \"../../tests/micro/hello_world/build/hello.elf\";",
        hello
    ));
    assert!(!names_tree(
        "    let elf = \"pkg/tests/micro/hello_world/build/hello.elf\";",
        hello
    ));
}

#[test]
fn ci_yields_the_external_data_features_the_exemption_reads() {
    let features = external_data_features(workspace_root());
    for expected in [
        "installed-firmware-tests",
        "installed-title-tests",
        "microtests",
    ] {
        assert!(
            features.iter().any(|f| f == expected),
            "{expected} is missing from the external-data features: {features:?}"
        );
    }
    assert!(
        features.iter().all(|f| !f.contains('/')),
        "a feature name carries no crate half: {features:?}"
    );
    let gated = format!("#[cfg(feature = \"{}\")]", features[0]);
    assert!(declares_an_external_data_feature(&gated, &features));
    assert!(!declares_an_external_data_feature(
        "#[cfg(test)]",
        &features
    ));
}

#[test]
fn ci_env_feature_list_reads_the_same_however_it_is_wrapped() {
    let expected = ["decrypt", "microtests", "ps3-hardware"];
    for text in [
        "# EXTERNAL_DATA_FEATURES=\"x/comment\"\nEXTERNAL_DATA_FEATURES=\"a/decrypt,b/microtests,c/ps3-hardware\"\n",
        "EXTERNAL_DATA_FEATURES=\"a/decrypt,b/micro\ntests,\n  c/ps3-hardware\n\"\nOTHER=\"d/other\"\n",
        "EXTERNAL_DATA_FEATURES=\"\r\na/decrypt \t,\r\nb/microtests,\r\nc/ps3-hardware\r\n\"\r\n",
    ] {
        assert_eq!(parse_external_data_features(text), expected, "{text}");
    }
}

/// A refusal is a panic, so these rows cannot join the table above.
#[test]
fn ci_env_feature_list_assigned_a_second_time_is_refused() {
    for second in [
        "EXTERNAL_DATA_FEATURES+=\",c/ps3-hardware\"",
        "EXTERNAL_DATA_FEATURES=\"a/decrypt\"",
        "export EXTERNAL_DATA_FEATURES=\"a/decrypt\"",
    ] {
        let text = format!("EXTERNAL_DATA_FEATURES=\"a/decrypt,b/microtests\"\n{second}\n");
        let Err(refusal) = std::panic::catch_unwind(|| parse_external_data_features(&text)) else {
            panic!("{second:?} changes the list the scripts read and was accepted");
        };
        let message = refusal.downcast_ref::<String>().map_or("", String::as_str);
        assert!(
            message.contains("assigns EXTERNAL_DATA_FEATURES 2 times"),
            "{second:?} was refused for another reason: {message:?}"
        );
    }
}

#[test]
fn no_test_names_a_tree_git_does_not_track() {
    let root = workspace_root();
    let trees = ignored_trees(root);

    let files: Vec<PathBuf> = workspace_rs_files(root)
        .into_iter()
        .filter(|f| is_test_file(f.strip_prefix(root).unwrap_or(f)) && !defines_the_boundary(f))
        .collect();
    assert!(
        !files.is_empty(),
        "no test files found under crates/apps/bridges"
    );

    let features = external_data_features(root);
    let mut violations = Vec::new();
    for file in &files {
        let source = fs::read_to_string(file)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", file.display()));
        if declares_an_external_data_feature(&source, &features)
            || manifest_gates(root, file, &features)
        {
            continue;
        }
        for (n, line) in source.lines().enumerate() {
            for tree in &trees {
                if names_tree(line, tree) {
                    let shown = file.strip_prefix(root).unwrap_or(file);
                    violations.push((shown.display().to_string(), n + 1, tree.name.clone()));
                    break;
                }
            }
        }
    }
    violations.sort();

    let mut report = String::new();
    for (file, line, tree) in &violations {
        report.push_str(&format!("  {file}:{line}  names {tree}\n"));
    }
    assert!(
        violations.is_empty(),
        "{} test line(s) name a tree git does not track. A test that \
         reads an operator-owned or built tree cannot run on a fresh \
clone: declare the dependency with an external-data feature, point the \
         test at committed data under tests/fixtures/, or delete it. \
Files carrying an external-data feature cfg, and the guards whose \
         subject is the boundary, are already exempt:\n{report}",
        violations.len()
    );
}
