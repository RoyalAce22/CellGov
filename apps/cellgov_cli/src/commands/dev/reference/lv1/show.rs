//! `cellgov dev ref lv1 show`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref lv1 show",
    lines: &[
        "cellgov dev ref lv1 show allocate_memory",
        "cellgov dev ref lv1 show --repository be.0.clock",
    ],
};

/// `cellgov dev ref lv1 show`
#[derive(Debug, clap::Args)]
#[command(after_help = query::EXIT_CODES)]
pub(crate) struct ShowArgs {
    /// A hypercall number or name, or a node path with --repository.
    pub key: String,
    /// Look up a repository node.
    #[arg(long)]
    pub repository: bool,
}

impl ReadsGlobals for ShowArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &ShowArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    query::run(globals, |db| {
        if args.repository {
            db.node(&args.key)
        } else {
            db.hypercall(&args.key)
        }
    })
}
