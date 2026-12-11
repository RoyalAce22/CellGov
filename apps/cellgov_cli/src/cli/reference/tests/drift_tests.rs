//! The committed `docs/cli/` pages against the generator.

use std::collections::BTreeMap;

use cellgov_testkit::paths::workspace_root;

use super::normalize::{
    normalize, FEATURE_COMMAND_HEADINGS, FEATURE_DEPENDENT, FOOTER_START, SCE_NOTE_HEADING,
    VFS_ROOT_ROW,
};
use super::render::FOOTER;
use super::*;

/// The whole reference as one text, page after page in name order.
fn rendered_text() -> String {
    joined(&render_pages(&command_tree()))
}

fn joined(pages: &[Page]) -> String {
    pages.iter().map(|page| page.body.as_str()).collect()
}

/// Each generated page by name.
fn generated_pages() -> BTreeMap<String, String> {
    render_pages(&command_tree())
        .into_iter()
        .map(|page| (page.name, page.body))
        .collect()
}

/// Each `.md` file of the committed `docs/cli/` by name.
fn committed_pages() -> BTreeMap<String, String> {
    let dir = workspace_root().join("docs/cli");
    let entries = std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display()));
    let mut pages = BTreeMap::new();
    for entry in entries {
        let path = entry
            .unwrap_or_else(|e| panic!("read entry of {}: {e}", dir.display()))
            .path();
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

#[test]
fn normalization_removes_the_feature_only_command() {
    let rendered = rendered_text();
    for heading in FEATURE_COMMAND_HEADINGS {
        if cfg!(feature = "decrypt") {
            assert!(rendered.contains(heading));
            assert!(!normalize(&rendered).contains(heading));
        } else {
            assert!(!rendered.contains(heading));
        }
    }
}

#[test]
fn the_normalizer_knows_the_footer_the_pages_end_with() {
    assert_eq!(FOOTER.lines().next(), Some(FOOTER_START));
}

#[test]
fn committed_cli_pages_match_the_generator() {
    let committed = committed_pages();
    let generated = generated_pages();
    let names = |pages: &BTreeMap<String, String>| pages.keys().cloned().collect::<Vec<_>>();
    assert_eq!(
        names(&committed),
        names(&generated),
        "docs/cli/ holds a missing or an extra page; regenerate with:\n  \
         cargo run --release -p cellgov_cli -- dev cli-gen"
    );
    assert!(generated.len() > 15, "only {} pages", generated.len());
    for (name, body) in &generated {
        assert_eq!(
            normalize(&committed[name]),
            normalize(body),
            "docs/cli/{name} is stale; regenerate with:\n  \
             cargo run --release -p cellgov_cli -- dev cli-gen"
        );
    }
}

/// The committed pages come from a build without `decrypt`, so only a
/// feature build needs the normalizer.
#[cfg(not(feature = "decrypt"))]
#[test]
fn a_default_build_matches_the_committed_pages_byte_for_byte() {
    let committed = committed_pages();
    let generated = generated_pages();
    assert_eq!(committed.len(), generated.len());
    for (name, body) in &generated {
        assert_eq!(
            committed[name].replace("\r\n", "\n"),
            body.replace("\r\n", "\n"),
            "docs/cli/{name}"
        );
    }
}

#[test]
fn the_feature_dependent_regions_are_found_in_the_committed_pages() {
    let committed: String = committed_pages().into_values().collect();
    assert!(
        committed.contains(SCE_NOTE_HEADING),
        "{SCE_NOTE_HEADING} names no region"
    );
    assert!(
        committed.contains(VFS_ROOT_ROW),
        "{VFS_ROOT_ROW} names no row"
    );
    let blanked = normalize(&committed).matches(FEATURE_DEPENDENT).count();
    assert!(
        blanked >= 5,
        "the gate blanked {blanked} regions; a rename would make it a byte gate again \
         under one feature set and a silent pass under the other"
    );
}

#[test]
fn drift_gate_sees_a_changed_flag_description_anywhere() {
    let committed = normalize(&rendered_text());
    for (place, arg) in [
        ("an ordinary flag", "quiet"),
        ("a flag next to a feature-dependent region", "no_color"),
    ] {
        let changed = joined(&render_pages(
            &command_tree().mut_arg(arg, |a| a.help("something else")),
        ));
        assert_ne!(normalize(&changed), committed, "{place}: --{arg}");
    }
}

/// Every subcommand name in the tree, without clap's own `help`.
fn command_names() -> Vec<String> {
    let mut out = Vec::new();
    collect_names(&command_tree(), &mut out);
    out
}

fn collect_names(cmd: &clap::Command, out: &mut Vec<String>) {
    for sub in cmd.get_subcommands() {
        if sub.get_name() == "help" {
            continue;
        }
        out.push(sub.get_name().to_string());
        collect_names(sub, out);
    }
}

#[test]
fn completions_are_produced_for_every_declared_shell() {
    use crate::cli::parse::CompletionShell;
    let names = command_names();
    assert!(
        names.len() > 40,
        "the tree declares {} commands",
        names.len()
    );
    for shell in [
        CompletionShell::Bash,
        CompletionShell::Zsh,
        CompletionShell::Pwsh,
    ] {
        let mut out = Vec::new();
        clap_complete::generate(
            crate::cli::cli_gen::generator(shell),
            &mut command_tree(),
            "cellgov",
            &mut out,
        );
        let script = String::from_utf8(out).expect("completion scripts are UTF-8");
        for name in &names {
            assert!(
                script.contains(name.as_str()),
                "{shell:?} script names no {name} verb"
            );
        }
        assert!(
            script.contains("--no-anchor-check"),
            "{shell:?} script names no leaf flag"
        );
    }
}
