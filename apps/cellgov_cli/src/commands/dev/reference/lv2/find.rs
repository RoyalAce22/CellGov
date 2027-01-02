//! `cellgov dev ref lv2 find`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref lv2 find",
    lines: &["cellgov dev ref lv2 find process --fw 4.93"],
};

/// `cellgov dev ref lv2 find`
#[derive(Debug, clap::Args)]
#[command(after_help = query::EXIT_CODES)]
pub(crate) struct FindArgs {
    /// Part of a syscall name. The search ignores ASCII case.
    #[arg(required_unless_present = "fw")]
    pub fragment: Option<String>,
    /// Select one firmware version.
    #[arg(long)]
    pub fw: Option<String>,
}

impl ReadsGlobals for FindArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &FindArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    query::run(globals, |db| {
        db.syscalls(args.fw.as_deref(), None, args.fragment.as_deref())
    })
}
