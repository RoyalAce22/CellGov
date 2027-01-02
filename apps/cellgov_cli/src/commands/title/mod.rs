//! `cellgov title`: installed games and their updates.

mod install;
mod install_update;
mod list;
mod orphan;
mod show;
mod uninstall;
mod verify;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::store_args::VfsOutput;

/// `cellgov title ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum TitleCommand {
    /// Install a base title from a PKG or a decrypted disc image.
    Install(install::InstallArgs),
    /// Install a GD/HG update PKG over an installed base.
    InstallUpdate(install_update::InstallUpdateArgs),
    /// Name every installed title, its base, and its updates.
    List(list::ListArgs),
    /// Report one installed title in full.
    Show(show::ShowArgs),
    /// Re-hash an installed title against its records.
    Verify(verify::VerifyArgs),
    /// Remove an installed title, or one of its versions.
    Uninstall(uninstall::UninstallArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[
    install::EXAMPLES,
    install_update::EXAMPLES,
    list::EXAMPLES,
    show::EXAMPLES,
    verify::EXAMPLES,
    uninstall::EXAMPLES,
];

impl TitleCommand {
    /// The `--output` of the verb, if the verb has one.
    pub(crate) fn store_output(&self) -> Option<&VfsOutput> {
        match self {
            Self::Install(args) => Some(&args.output),
            Self::InstallUpdate(args) => Some(&args.output),
            Self::Uninstall(args) => Some(&args.output),
            Self::List(_) | Self::Show(_) | Self::Verify(_) => None,
        }
    }
}

impl ReadsGlobals for TitleCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Install(args) => args.globals_read(),
            Self::InstallUpdate(args) => args.globals_read(),
            Self::List(args) => args.globals_read(),
            Self::Show(args) => args.globals_read(),
            Self::Verify(args) => args.globals_read(),
            Self::Uninstall(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &TitleCommand,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        TitleCommand::Install(args) => install::run(args, globals),
        TitleCommand::InstallUpdate(args) => install_update::run(args, globals),
        TitleCommand::List(args) => list::run(args, globals),
        TitleCommand::Show(args) => show::run(args, globals),
        TitleCommand::Verify(args) => verify::run(args, globals),
        TitleCommand::Uninstall(args) => uninstall::run(args, globals),
    }
}

#[cfg(test)]
#[path = "tests/report_tests.rs"]
mod report_tests;

#[cfg(test)]
#[path = "tests/version_label_tests.rs"]
mod version_label_tests;
