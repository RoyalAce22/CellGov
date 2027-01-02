//! `cellgov dev ref facts tag`: the tags of the facts.

mod add;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

/// `cellgov dev ref facts tag ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum TagCommand {
    /// Add one tag with its description.
    Add(add::AddArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[add::EXAMPLES];

impl ReadsGlobals for TagCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Add(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &TagCommand,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        TagCommand::Add(args) => add::run(args, globals),
    }
}
