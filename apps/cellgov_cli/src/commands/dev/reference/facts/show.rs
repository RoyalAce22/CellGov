//! `cellgov dev ref facts show`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref facts show",
    lines: &["cellgov dev ref facts show hw.ppu.kernel_partition.1 --all"],
};

/// `cellgov dev ref facts show`
#[derive(Debug, clap::Args)]
#[command(after_help = query::EXIT_CODES)]
pub(crate) struct ShowArgs {
    /// The fact id.
    pub id: String,
    /// Include withdrawn facts.
    #[arg(long)]
    pub all: bool,
}

impl ReadsGlobals for ShowArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &ShowArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    query::run(globals, |db| db.fact(&args.id, args.all))
}
