//! `cellgov dev ref lv1 list`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref lv1 list",
    lines: &[
        "cellgov dev ref lv1 list --fw 4.93 --state answered",
        "cellgov dev ref lv1 list --repository",
    ],
};

/// `cellgov dev ref lv1 list`
#[derive(Debug, clap::Args)]
#[command(after_help = query::EXIT_CODES)]
pub(crate) struct ListArgs {
    /// List repository nodes.
    #[arg(long, conflicts_with = "state")]
    pub repository: bool,
    /// Select one firmware version.
    #[arg(long)]
    pub fw: Option<String>,
    /// Select hypercalls by state.
    #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(cellgov_lv1_archive::HYPERCALL_STATES.iter().copied()))]
    pub state: Option<String>,
}

impl ReadsGlobals for ListArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &ListArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    query::run(globals, |db| {
        if args.repository {
            db.repository(args.fw.as_deref())
        } else {
            db.hypercalls(args.fw.as_deref(), args.state.as_deref())
        }
    })
}
