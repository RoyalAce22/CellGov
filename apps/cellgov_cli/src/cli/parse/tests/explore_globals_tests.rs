//! Which `explore` form reads `--vfs-root`.

use clap::Parser as _;

use super::globals::{Reads, ReadsGlobals as _};
use super::Cli;
use crate::commands::Command;

fn command_of(argv: &[&str]) -> Command {
    let mut full = vec!["cellgov"];
    full.extend_from_slice(argv);
    Cli::try_parse_from(full)
        .expect("clap accepts this invocation")
        .command
}

#[test]
fn explore_title_reads_the_vfs_root_the_boot_family_does() {
    let command = command_of(&["explore", "title", "--title", "synthetic"]);
    assert_eq!(command.globals_read().vfs_root, Reads::Yes);
}

#[test]
fn a_scenario_or_microtest_exploration_reads_no_vfs_root() {
    for argv in [
        vec!["explore", "fairness"],
        vec!["explore", "micro", "barrier_wakeup"],
    ] {
        assert_eq!(
            command_of(&argv).globals_read().vfs_root,
            Reads::No,
            "{argv:?}"
        );
    }
}
