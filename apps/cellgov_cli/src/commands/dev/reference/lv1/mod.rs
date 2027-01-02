//! `cellgov dev ref lv1`: LV1 hypercalls and repository nodes.

mod find;
mod list;
mod show;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

/// `cellgov dev ref lv1 ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum Lv1Command {
    /// List hypercalls or repository nodes.
    List(list::ListArgs),
    /// Show a hypercall and its sites or a repository node and its reads.
    Show(show::ShowArgs),
    /// Find kernel sites and repository records by address or firmware.
    Find(find::FindArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[list::EXAMPLES, show::EXAMPLES, find::EXAMPLES];

impl ReadsGlobals for Lv1Command {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::List(args) => args.globals_read(),
            Self::Show(args) => args.globals_read(),
            Self::Find(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &Lv1Command,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        Lv1Command::List(args) => list::run(args, globals),
        Lv1Command::Show(args) => show::run(args, globals),
        Lv1Command::Find(args) => find::run(args, globals),
    }
}
