//! `cellgov scenario list`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::scenarios::SCENARIOS;

pub(super) const EXAMPLES: Examples = Examples {
    path: "scenario list",
    lines: &["cellgov scenario list"],
};

/// `cellgov scenario list`
#[derive(Debug, clap::Args)]
pub(crate) struct ListArgs {}

impl ReadsGlobals for ListArgs {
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

pub(super) fn run(_args: &ListArgs, _globals: &Globals) -> Result<CommandExitCode, CommandError> {
    for name in SCENARIOS {
        println!("{name}");
    }
    Ok(CommandExitCode::SUCCESS)
}
