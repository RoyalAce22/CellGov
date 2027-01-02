//! `cellgov dev ref facts check`.

use super::notes::TABLES_NOTE;
use super::tables;
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref facts check",
    lines: &["cellgov dev ref facts check"],
};

/// `cellgov dev ref facts check`
#[derive(Debug, clap::Args)]
#[command(after_help = TABLES_NOTE)]
pub(crate) struct CheckArgs {}

impl ReadsGlobals for CheckArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(_args: &CheckArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    // A build of the database fails on tables that break a rule, so `check` reads the text.
    query::print(&tables::check(query::reference_dir())?, globals)
}
