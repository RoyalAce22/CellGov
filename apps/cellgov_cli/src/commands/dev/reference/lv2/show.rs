//! `cellgov dev ref lv2 show`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref lv2 show",
    lines: &[
        "cellgov dev ref lv2 show sys_process_getpid",
        "cellgov dev ref lv2 show 1 --format json",
    ],
};

/// `cellgov dev ref lv2 show`
#[derive(Debug, clap::Args)]
#[command(after_help = query::EXIT_CODES)]
pub(crate) struct ShowArgs {
    /// A decimal syscall slot number or a name from the archive.
    pub key: String,
}

impl ReadsGlobals for ShowArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &ShowArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    query::run(globals, |db| db.syscall(&args.key))
}
