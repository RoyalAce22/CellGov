//! What the command tree declares in each build, and the names it keeps free.

use clap::CommandFactory as _;

use super::*;
use crate::cli::scenarios::SCENARIOS;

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
