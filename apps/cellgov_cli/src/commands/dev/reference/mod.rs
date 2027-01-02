//! `cellgov dev ref`: queries of the shared reference database, and changes to the facts tables.

pub(crate) mod facts;
pub(crate) mod lv1;
pub(crate) mod lv2;
mod query;
mod sql;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use facts::FactsCommand;
use lv1::Lv1Command;
use lv2::Lv2Command;

/// `cellgov dev ref ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum RefCommand {
    /// Inspect LV1 hypercalls and repository nodes.
    #[command(subcommand)]
    Lv1(Lv1Command),
    /// Inspect LV2 syscall slots and firmware releases.
    #[command(subcommand)]
    Lv2(Lv2Command),
    /// Look up, add and change facts and their sources.
    #[command(subcommand)]
    Facts(FactsCommand),
    /// Run one read-only SQL statement. Quote the query to preserve spaces and shell punctuation.
    Sql(sql::SqlArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[sql::EXAMPLES];

impl ReadsGlobals for RefCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Lv1(command) => command.globals_read(),
            Self::Lv2(command) => command.globals_read(),
            Self::Facts(command) => command.globals_read(),
            Self::Sql(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &RefCommand,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        RefCommand::Lv1(command) => lv1::run(command, globals),
        RefCommand::Lv2(command) => lv2::run(command, globals),
        RefCommand::Facts(command) => facts::run(command, globals),
        RefCommand::Sql(args) => sql::run(args, globals),
    }
}
