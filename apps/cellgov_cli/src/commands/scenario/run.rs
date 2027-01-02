//! `cellgov scenario run`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::scenarios::{report, run_scenario, SCENARIOS};

pub(super) const EXAMPLES: Examples = Examples {
    path: "scenario run",
    lines: &["cellgov scenario run fairness"],
};

/// `cellgov scenario run`
#[derive(Debug, clap::Args)]
pub(crate) struct RunArgs {
    /// Scenario name.
    #[arg(value_name = "NAME")]
    pub name: String,
}

impl ReadsGlobals for RunArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::No,
            format: Reads::No,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

pub(super) fn run(args: &RunArgs, _globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let name = &args.name;
    match run_scenario(name) {
        Some((label, result)) => {
            println!("{}", report(label, &result));
            Ok(CommandExitCode::SUCCESS)
        }
        None => Err(CommandError::failed(format!(
            "unknown scenario: {name}\navailable: {}",
            SCENARIOS.join(", ")
        ))),
    }
}
