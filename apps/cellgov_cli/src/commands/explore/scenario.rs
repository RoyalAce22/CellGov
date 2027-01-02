//! `cellgov explore <SCENARIO>`, the form without a verb.

use cellgov_explore::ExplorationConfig;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads};
use crate::cli::reference::Examples;
use crate::cli::scenarios::{scenario_factory, SCENARIOS};

use super::report::report_exploration;

pub(super) const EXAMPLES: Examples = Examples {
    path: "explore",
    lines: &[
        "cellgov explore fairness",
        "cellgov explore dma --format json",
    ],
};

/// The global flags that the form without a verb reads.
pub(super) const GLOBALS_READ: GlobalsRead = GlobalsRead {
    vfs_root: Reads::No,
    format: Reads::Yes,
    quiet: Reads::No,
    verbose: Reads::No,
    force_ansi: Reads::No,
};

pub(super) fn run(
    target: Option<&str>,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    // Clap requires `SCENARIO` when the command has no subcommand.
    let Some(target) = target else {
        return Err(CommandError::failed(
            "explore: no scenario, micro-test or title named",
        ));
    };
    let Some(factory) = scenario_factory(target) else {
        return Err(CommandError::failed(format!(
            "unknown scenario: {target}\navailable: {}",
            SCENARIOS.join(", ")
        )));
    };
    let config = ExplorationConfig::default();
    let result = cellgov_explore::explore(|| factory().build_runtime(), &config);
    Ok(report_exploration(
        "scenario",
        target,
        result,
        globals.format,
    ))
}
