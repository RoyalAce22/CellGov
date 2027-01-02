//! `cellgov scenario`: run a synthetic SPU/PPU scenario.

mod dump;
mod list;
mod run;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

/// `cellgov scenario ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum ScenarioCommand {
    /// Name every synthetic scenario.
    List(list::ListArgs),
    /// Run one scenario and print its report.
    Run(run::RunArgs),
    /// Run one scenario and print every trace record.
    Dump(dump::DumpArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[list::EXAMPLES, run::EXAMPLES, dump::EXAMPLES];

impl ReadsGlobals for ScenarioCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::List(args) => args.globals_read(),
            Self::Run(args) => args.globals_read(),
            Self::Dump(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &ScenarioCommand,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        ScenarioCommand::List(args) => list::run(args, globals),
        ScenarioCommand::Run(args) => run::run(args, globals),
        ScenarioCommand::Dump(args) => dump::run(args, globals),
    }
}
