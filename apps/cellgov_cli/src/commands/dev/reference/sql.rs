//! `cellgov dev ref sql`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref sql",
    lines: &["cellgov dev ref sql SELECT fw FROM firmware ORDER BY fw"],
};

/// `cellgov dev ref sql`
#[derive(Debug, clap::Args)]
#[command(after_help = query::EXIT_CODES)]
pub(crate) struct SqlArgs {
    /// A query over the archives and their shared ref_key table.
    #[arg(required = true, num_args = 1..)]
    pub query: Vec<String>,
}

impl ReadsGlobals for SqlArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &SqlArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    query::run(globals, |db| db.sql(&args.query.join(" ")))
}
