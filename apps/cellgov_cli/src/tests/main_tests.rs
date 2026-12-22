//! Dispatch coverage: every command the tree declares reaches a
//! handler.

use clap::CommandFactory as _;

use super::*;

/// Every leaf `dispatch` and `dispatch_dev` route, as the path an
/// operator types.
fn declared_paths() -> Vec<String> {
    let mut out = Vec::new();
    collect(&Cli::command(), &mut Vec::new(), &mut out);
    out
}

fn collect(command: &clap::Command, prefix: &mut Vec<String>, out: &mut Vec<String>) {
    let mut leaf = true;
    for sub in command.get_subcommands() {
        // `help` is clap's own, not one this binary dispatches.
        if sub.get_name() == "help" {
            continue;
        }
        leaf = false;
        prefix.push(sub.get_name().to_string());
        collect(sub, prefix, out);
        prefix.pop();
    }
    if leaf && !prefix.is_empty() {
        out.push(prefix.join(" "));
    }
}

/// The routes `dispatch` matches on, spelled the way an operator types
/// them. A command declared in the tree and missing here would parse
/// and then reach no handler.
const DISPATCHED: &[&str] = &[
    "status",
    "firmware install",
    "firmware list",
    "firmware show",
    "firmware verify",
    "firmware verify-pups",
    "firmware kernels",
    "firmware uninstall",
    "title install",
    "title install-update",
    "title list",
    "title show",
    "title verify",
    "title uninstall",
    "keys show",
    "keys import",
    "keys remove",
    "self decrypt",
    "boot run",
    "boot bench",
    "boot bench-once",
    "diff compare",
    "diff observations",
    "diff diverge",
    "diff zoom",
    "explore",
    "explore micro",
    "explore title",
    "scenario list",
    "scenario run",
    "scenario dump",
    "ps3 status",
    "ps3 deploy",
    "ps3 run",
    "ps3 fetch",
    "ps3 cleanup",
    "ps3 capture",
    "ps3 convert",
    "ps3 unlock",
    "ps3 peek",
    "dev ref lv1 list",
    "dev ref lv1 show",
    "dev ref lv1 find",
    "dev ref lv2 list",
    "dev ref lv2 show",
    "dev ref lv2 find",
    "dev ref facts list",
    "dev ref facts show",
    "dev ref facts find",
    "dev ref sql",
    "dev disasm",
    "dev spu-disasm",
    "dev spu-census",
    "dev ppu-census",
    "dev ppu-coverage-gen",
    "dev prx-imports",
    "dev funcs",
    "dev lv2-discover",
    "dev lv2-census",
    "dev hypercall-census",
    "dev repository-census",
    #[cfg(feature = "decrypt")]
    "dev lv2-extract",
    #[cfg(feature = "decrypt")]
    "dev caller-census",
    "dev rpcs3-attribute",
    "dev fixture-gen",
    "dev titles-gen",
    "dev cli-gen",
    "dev workspace-gen",
    "dev relations-gen",
    "dev relations-check",
    "dev completions",
    "dev gen-manifest",
    "dev record-anchors",
    "dev oracle-gap",
    "dev ppu-trace-replay",
    "dev fuzz ppu-instruction",
    "dev fuzz ppu-sequence",
    "dev fuzz spu-instruction",
    "dev fuzz spu-sequence",
    "dev fuzz semantic",
    "dev fuzz raw",
    "dev fuzz census",
    "dev fuzz census-merge",
    "dev fuzz replay",
    "dev fuzz evaluate",
    "dev fuzz compare",
    "dev fuzz smoke",
    "dev fuzz promote",
    "dev fuzz spu-reference",
    "dev fuzz ppu-reference",
    "dev fuzz spu-documented",
];

#[test]
#[cfg(not(feature = "decrypt"))]
fn default_help_exposes_no_decrypt_dev_entry_points() {
    let command = Cli::command();
    let dev = command
        .find_subcommand("dev")
        .expect("the tree declares dev");
    assert!(dev.find_subcommand("lv2-extract").is_none());
    assert!(dev.find_subcommand("caller-census").is_none());
}

/// The long help of `dev <subcommand>` in the built CLI tree.
#[cfg(feature = "decrypt")]
fn help_of(subcommand: &str) -> String {
    let mut command = Cli::command();
    command.build();
    let dev = command
        .find_subcommand("dev")
        .expect("the tree declares dev");
    let mut sub = dev
        .find_subcommand(subcommand)
        .unwrap_or_else(|| panic!("the decrypt tree declares dev {subcommand}"))
        .clone();
    sub.render_long_help().to_string()
}

/// Each decrypt-only dev command and the flag texts its long help shows.
#[cfg(feature = "decrypt")]
const DECRYPT_HELP: &[(&str, &[&str])] = &[
    (
        "caller-census",
        &["--all", "--fw <VERSION>", "--output-dir <DIR>"],
    ),
    (
        "lv2-extract",
        &["--fw <VERSION>", "--output-dir <DIR>", "only installed"],
    ),
];

#[test]
#[cfg(feature = "decrypt")]
fn every_decrypt_dev_command_documents_its_flags() {
    assert_eq!(DECRYPT_HELP.len(), 2);
    for (subcommand, needles) in DECRYPT_HELP {
        let help = help_of(subcommand);
        for needle in *needles {
            assert!(
                help.contains(needle),
                "dev {subcommand}: help lacks {needle:?}\n{help}"
            );
        }
    }
}

#[test]
#[cfg(feature = "decrypt")]
fn lv2_extract_accepts_the_vfs_root_and_json_globals() {
    let argv: Vec<String> = [
        "cellgov",
        "--vfs-root",
        "store/dev_hdd0",
        "--format",
        "json",
        "dev",
        "lv2-extract",
        "--fw",
        "4.93",
        "--output-dir",
        "output",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    let cli = parse::try_parse(&argv).expect("the extraction invocation parses");
    assert_eq!(parse::global_refusal(&cli), None);
}

#[test]
fn every_declared_command_is_dispatched() {
    let declared = declared_paths();
    for path in &declared {
        assert!(
            DISPATCHED.contains(&path.as_str()),
            "{path} is in the tree but not in the dispatch table",
        );
    }
    for path in DISPATCHED {
        // `explore` is the one command with both a positional form and
        // a subcommand, so the walk reports only the subcommand.
        if *path == "explore" {
            continue;
        }
        assert!(
            declared.contains(&(*path).to_string()),
            "{path} is dispatched but no longer in the tree",
        );
    }
}

#[test]
fn format_refusal_names_verify_data_as_a_supported_reader() {
    let argv: Vec<String> = ["cellgov", "--format", "json", "scenario", "list"]
        .into_iter()
        .map(str::to_string)
        .collect();
    let cli = parse::try_parse(&argv).expect("the invocation parses before global validation");
    let refusal = parse::global_refusal(&cli).expect("scenario list does not render a report");
    assert!(refusal.contains("verify-pups"), "{refusal}");
}

#[test]
fn verify_data_help_limits_installed_checks_to_archive_backed_entries() {
    let mut command = Cli::command();
    command.build();
    let firmware = command
        .find_subcommand("firmware")
        .expect("the tree declares firmware");
    let mut verify_pups = firmware
        .find_subcommand("verify-pups")
        .expect("the tree declares firmware verify-pups")
        .clone();
    let help = verify_pups.render_long_help().to_string();
    assert!(
        help.contains("whose PUP hash names an archive row matched"),
        "{help}"
    );
}

#[test]
fn a_scenario_name_no_longer_shadows_a_top_level_command() {
    let command = Cli::command();
    let top: Vec<&str> = command
        .get_subcommands()
        .map(clap::Command::get_name)
        .collect();
    for name in SCENARIOS {
        assert!(
            !top.contains(name),
            "scenario {name:?} collides with a top-level command",
        );
    }
}

#[test]
fn a_scenario_name_no_longer_shadows_an_explore_verb() {
    let command = Cli::command();
    let explore = command
        .find_subcommand("explore")
        .expect("the tree declares explore");
    let verbs: Vec<&str> = explore
        .get_subcommands()
        .map(clap::Command::get_name)
        .collect();
    assert!(
        verbs.len() > 1,
        "explore declares {} verb(s), so the walk found nothing to check",
        verbs.len()
    );
    for name in SCENARIOS {
        assert!(
            !verbs.contains(name),
            "scenario {name:?} collides with an explore verb, which clap resolves first",
        );
    }
}
