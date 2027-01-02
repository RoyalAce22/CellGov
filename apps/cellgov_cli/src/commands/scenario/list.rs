//! `cellgov scenario list`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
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
            vfs_root: false,
            format: false,
            quiet: false,
            verbose: false,
            force_ansi: false,
        }
    }
}

pub(super) fn run(_args: &ListArgs, _globals: &Globals) -> Result<CommandExitCode, CommandError> {
    for name in SCENARIOS {
        println!("{name}");
    }
    Ok(CommandExitCode::SUCCESS)
}
