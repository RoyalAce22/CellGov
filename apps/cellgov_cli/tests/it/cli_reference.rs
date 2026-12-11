//! The help an operator reads, and the two generators that publish it.
//! Self-contained.

use cellgov_testkit::paths::workspace_root;
use cellgov_testkit::scratch::scratch_labeled;
use std::process::Command;

#[path = "../../src/cli/reference/normalize.rs"]
mod normalize;

use normalize::normalize;

fn cellgov(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cellgov"))
        .args(args)
        .output()
        .expect("spawn cellgov")
}

fn help(path: &[&str]) -> String {
    let mut args = path.to_vec();
    args.push("--help");
    let out = cellgov(&args);
    assert!(out.status.success(), "{path:?} --help exits 0");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn marked_region<'a>(document: &'a str, start: &str, end: &str) -> &'a str {
    let after_start = document.split_once(start).expect("region start").1;
    after_start.split_once(end).expect("region end").0
}

#[test]
fn committed_workspace_regions_match_the_generator() {
    let source = workspace_root().join("docs/architecture/workspace.md");
    let scratch = scratch_labeled("workspace-gen");
    let output = scratch.join("workspace.md");
    std::fs::copy(&source, &output).expect("copy workspace document");
    let result = cellgov(&[
        "dev",
        "workspace-gen",
        "--output",
        output.to_str().expect("UTF-8 path"),
    ]);
    assert!(
        result.status.success(),
        "workspace-gen failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let committed = std::fs::read_to_string(source).expect("read committed workspace document");
    let generated = std::fs::read_to_string(output).expect("read generated workspace document");
    for (start, end) in [
        (
            "<!-- workspace-gen:dag:start -->",
            "<!-- workspace-gen:dag:end -->",
        ),
        (
            "<!-- workspace-gen:external:start -->",
            "<!-- workspace-gen:external:end -->",
        ),
    ] {
        assert_eq!(
            marked_region(&committed, start, end),
            marked_region(&generated, start, end)
        );
    }
}

/// The verbs a help text lists under `Commands:`, without clap's own
/// `help`.
fn verbs(text: &str) -> Vec<String> {
    let Some(section) = text.split("Commands:\n").nth(1) else {
        return Vec::new();
    };
    section
        .lines()
        .take_while(|l| !l.trim().is_empty())
        .filter_map(|l| l.split_whitespace().next())
        .filter(|name| *name != "help")
        .map(str::to_string)
        .collect()
}

/// Every command path, `cellgov` itself first, with the help text it
/// prints, found by one walk over the binary's own help.
///
/// One call starts the binary once for each path.
fn help_tree() -> Vec<(Vec<String>, String)> {
    let mut out = Vec::new();
    walk(&[], &mut out);
    out
}

fn walk(path: &[String], out: &mut Vec<(Vec<String>, String)>) {
    let borrowed: Vec<&str> = path.iter().map(String::as_str).collect();
    let text = help(&borrowed);
    let verbs = verbs(&text);
    out.push((path.to_vec(), text));
    for verb in verbs {
        let mut child = path.to_vec();
        child.push(verb);
        walk(&child, out);
    }
}

/// Every command path that takes arguments and does not dispatch to a
/// verb, with its help.
fn leaves() -> Vec<(Vec<String>, String)> {
    help_tree()
        .into_iter()
        .filter(|(path, text)| !path.is_empty() && verbs(text).is_empty())
        .collect()
}

/// Every command path below `cellgov` that only dispatches to verbs,
/// with its help.
fn nouns() -> Vec<(Vec<String>, String)> {
    help_tree()
        .into_iter()
        .filter(|(path, text)| {
            // `explore` carries a positional of its own alongside its
            // verbs, so its help leads with examples the way a leaf's does.
            !path.is_empty() && !verbs(text).is_empty() && !text.contains("\nArguments:\n")
        })
        .collect()
}

/// Each `.md` file of a reference directory, by name.
fn pages_in(dir: &std::path::Path) -> std::collections::BTreeMap<String, String> {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display()));
    let mut pages = std::collections::BTreeMap::new();
    for entry in entries {
        let path = entry.expect("read a directory entry").path();
        if path.extension().is_some_and(|ext| ext == "md") {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
            pages.insert(name, text);
        }
    }
    pages
}

/// Every command path the committed reference gives a section, as the
/// path an operator types.
fn documented_paths() -> Vec<Vec<String>> {
    let pages = pages_in(&workspace_root().join("docs/cli"));
    pages
        .values()
        .flat_map(|page| page.lines())
        .filter(|l| l.starts_with('#'))
        .filter_map(|l| l.split('`').nth(1).map(str::to_string))
        .filter_map(|p| {
            p.strip_prefix("cellgov").map(|rest| {
                rest.split_whitespace()
                    .map(str::to_string)
                    .collect::<Vec<String>>()
            })
        })
        .collect()
}

/// The documented paths no deeper section extends.
fn documented_leaves() -> Vec<Vec<String>> {
    let all = documented_paths();
    all.iter()
        .filter(|p| !p.is_empty())
        .filter(|p| {
            !all.iter()
                .any(|q| q.len() > p.len() && q.starts_with(p.as_slice()))
        })
        .cloned()
        .collect()
}

#[test]
fn the_help_walk_finds_exactly_the_leaves_the_reference_documents() {
    let mut walked: Vec<Vec<String>> = leaves().into_iter().map(|(path, _)| path).collect();
    #[cfg(feature = "decrypt")]
    walked.retain(|path| {
        let heading = format!("## `cellgov {}`", path.join(" "));
        !normalize::FEATURE_COMMAND_HEADINGS.contains(&heading.as_str())
    });
    let mut documented = documented_leaves();
    assert!(
        documented.len() > 30,
        "the reference documents {} leaves",
        documented.len()
    );
    walked.sort();
    documented.sort();
    assert_eq!(
        walked, documented,
        "the help walk and the reference disagree about the command tree"
    );
}

#[test]
fn a_noun_that_only_dispatches_verbs_prints_no_examples() {
    let nouns = nouns();
    assert!(nouns.len() > 5, "the walk found {} nouns", nouns.len());
    for (noun, text) in nouns {
        assert!(
            !text.contains("\nExamples:\n"),
            "{noun:?} dispatches verbs and should lead with them:\n{text}"
        );
        assert!(
            text.contains("\nCommands:\n"),
            "{noun:?} lists no verbs:\n{text}"
        );
    }
}

#[test]
fn a_command_with_both_a_positional_and_verbs_still_leads_with_examples() {
    let text = help(&["explore"]);
    let examples = text
        .find("\nExamples:\n")
        .unwrap_or_else(|| panic!("explore help has no examples block:\n{text}"));
    for heading in ["\nCommands:\n", "\nArguments:\n", "\nOptions:\n"] {
        let at = text
            .find(heading)
            .unwrap_or_else(|| panic!("explore help has no {heading:?}:\n{text}"));
        assert!(examples < at, "examples belong before {heading:?}:\n{text}");
    }
}

#[test]
fn every_leaf_help_leads_with_examples_before_the_flag_table() {
    let leaves = leaves();
    assert!(leaves.len() > 30, "the walk found {} leaves", leaves.len());
    for (leaf, text) in leaves {
        let examples = text
            .find("\nExamples:\n")
            .unwrap_or_else(|| panic!("{leaf:?} help has no examples block:\n{text}"));
        let usage = text.find("\nUsage: ").expect("every help states its usage");
        assert!(
            usage < examples,
            "{leaf:?}: examples belong after the usage line:\n{text}"
        );
        for heading in ["\nOptions:\n", "\nArguments:\n"] {
            if let Some(at) = text.find(heading) {
                assert!(
                    examples < at,
                    "{leaf:?}: examples belong before {heading:?}:\n{text}"
                );
            }
        }
    }
}

#[test]
fn every_example_the_help_prints_invokes_the_command_it_appears_under() {
    let leaves = leaves();
    assert!(leaves.len() > 30, "the walk found {} leaves", leaves.len());
    for (leaf, text) in leaves {
        let block = text
            .split("\nExamples:\n")
            .nth(1)
            .expect("the leaf leads with examples");
        let expected = format!("cellgov {}", leaf.join(" "));
        let lines: Vec<&str> = block
            .lines()
            .take_while(|l| !l.trim().is_empty())
            .map(str::trim)
            .collect();
        assert!(
            (1..=3).contains(&lines.len()),
            "{leaf:?} prints {} examples",
            lines.len()
        );
        for line in lines {
            assert!(
                line.starts_with(&expected),
                "{line:?} is not a {expected:?}"
            );
        }
    }
}

#[test]
fn cli_gen_writes_the_committed_reference() {
    let out_dir = scratch_labeled("cli_gen");
    let generated = out_dir.join("cli");
    std::fs::create_dir_all(&generated).expect("create the output directory");
    let stale = format!(
        "# A page no command writes\n\n{}\n",
        normalize::FOOTER_START
    );
    std::fs::write(generated.join("stale.md"), stale).expect("seed a stale page");
    let notes = "Hand-written notes that share the directory.\n";
    std::fs::write(generated.join("notes.md"), notes).expect("seed a hand-written file");

    let mut runs = Vec::new();
    for _ in 0..2 {
        let out = cellgov(&[
            "dev",
            "cli-gen",
            "--output",
            &generated.display().to_string(),
        ]);
        assert!(
            out.status.success(),
            "cli-gen failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let mut pages = pages_in(&generated);
        assert_eq!(
            pages.remove("notes.md").as_deref(),
            Some(notes),
            "cli-gen removed or changed a file it did not write"
        );
        runs.push(pages);
    }
    assert_eq!(runs[0], runs[1], "two cli-gen runs wrote different pages");

    let committed = pages_in(&workspace_root().join("docs/cli"));
    let written = &runs[1];
    assert_eq!(
        committed.keys().collect::<Vec<_>>(),
        written.keys().collect::<Vec<_>>(),
        "docs/cli/ holds a missing or an extra page; regenerate with `cellgov dev cli-gen`"
    );
    for (name, body) in written {
        assert_eq!(
            normalize(&committed[name]),
            normalize(body),
            "docs/cli/{name} is stale; regenerate with `cellgov dev cli-gen`"
        );
    }
}

#[test]
fn completions_reach_stdout_for_every_shell() {
    let names: Vec<String> = documented_paths()
        .into_iter()
        .filter_map(|p| p.last().cloned())
        .collect();
    assert!(
        names.len() > 40,
        "the reference names {} commands",
        names.len()
    );
    for (shell, marker) in [
        ("bash", "_cellgov()"),
        ("zsh", "#compdef cellgov"),
        ("pwsh", "Register-ArgumentCompleter"),
    ] {
        let out = cellgov(&["dev", "completions", shell]);
        assert!(out.status.success(), "{shell}: {:?}", out.status);
        let script = String::from_utf8_lossy(&out.stdout);
        assert!(script.contains(marker), "{shell} script has no {marker:?}");
        for name in &names {
            assert!(
                script.contains(name.as_str()),
                "{shell} script does not name {name}"
            );
        }
        assert!(
            script.contains("--no-anchor-check"),
            "{shell} script names no leaf flag"
        );
        assert!(
            out.stderr.is_empty(),
            "{shell} wrote to stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn an_unknown_shell_is_a_usage_error() {
    let out = cellgov(&["dev", "completions", "fish"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("bash"),
        "the refusal lists what it takes:\n{stderr}"
    );
}
