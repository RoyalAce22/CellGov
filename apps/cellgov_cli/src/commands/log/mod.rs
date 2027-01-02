//! `cellgov log`: the logs of the last boots.

mod share;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

/// `cellgov log ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum LogCommand {
    /// Put the log files of a boot into one `.tar.gz` file.
    Share(share::ShareArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[share::EXAMPLES];

impl ReadsGlobals for LogCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Share(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &LogCommand,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        LogCommand::Share(args) => share::run(args, globals),
    }
}
