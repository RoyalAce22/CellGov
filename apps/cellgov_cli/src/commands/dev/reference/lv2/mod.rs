//! `cellgov dev ref lv2`: LV2 syscall slots and firmware releases.

mod find;
mod list;
mod show;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

/// `cellgov dev ref lv2 ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum Lv2Command {
    /// List syscall slots, firmware releases or PUPs.
    List(list::ListArgs),
    /// Show a slot's behaviour and fidelity with each firmware's census row.
    Show(show::ShowArgs),
    /// Find slots by name or firmware.
    Find(find::FindArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[list::EXAMPLES, show::EXAMPLES, find::EXAMPLES];

impl ReadsGlobals for Lv2Command {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::List(args) => args.globals_read(),
            Self::Show(args) => args.globals_read(),
            Self::Find(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &Lv2Command,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        Lv2Command::List(args) => list::run(args, globals),
        Lv2Command::Show(args) => show::run(args, globals),
        Lv2Command::Find(args) => find::run(args, globals),
    }
}
