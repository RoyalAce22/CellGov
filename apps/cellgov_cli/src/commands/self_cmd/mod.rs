//! `cellgov self`: operations on a SELF outside the store.

mod decrypt;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

/// `cellgov self ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum SelfCommand {
    /// Write a SELF's plaintext ELF to a file.
    Decrypt(decrypt::DecryptArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[decrypt::EXAMPLES];

impl ReadsGlobals for SelfCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Decrypt(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &SelfCommand,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        SelfCommand::Decrypt(args) => decrypt::run(args, globals),
    }
}
