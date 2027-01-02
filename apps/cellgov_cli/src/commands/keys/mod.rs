//! `cellgov keys`: the operator's key vault.

mod import;
mod remove;
mod show;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::store_args::VfsOutput;

/// `cellgov keys ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum KeysCommand {
    /// Inventory of the vault a decrypt would read.
    Show(show::ShowArgs),
    /// Normalize a keys file or directory into the store's vault.
    Import(import::ImportArgs),
    /// Delete the store's vault.
    Remove(remove::RemoveArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[show::EXAMPLES, import::EXAMPLES, remove::EXAMPLES];

impl KeysCommand {
    /// The `--output` of the verb, if the verb has one.
    pub(crate) fn store_output(&self) -> Option<&VfsOutput> {
        match self {
            Self::Show(args) => Some(&args.output),
            Self::Import(args) => Some(&args.output),
            Self::Remove(args) => Some(&args.output),
        }
    }
}

impl ReadsGlobals for KeysCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Show(args) => args.globals_read(),
            Self::Import(args) => args.globals_read(),
            Self::Remove(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &KeysCommand,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        KeysCommand::Show(args) => show::run(args, globals),
        KeysCommand::Import(args) => import::run(args, globals),
        KeysCommand::Remove(args) => remove::run(args, globals),
    }
}
