//! `cellgov firmware`: installed PS3 system software.

mod checked_entry;
mod install;
mod kernels;
mod list;
mod show;
mod uninstall;
mod verify;
mod verify_pups;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::store_args::VfsOutput;

/// `cellgov firmware ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum FirmwareCommand {
    /// Install system software from a PS3UPDAT.PUP.
    Install(install::InstallArgs),
    /// Name every installed firmware version.
    List(list::ListArgs),
    /// Report one installed version in full.
    Show(show::ShowArgs),
    /// Re-hash an installed version against its manifest and record.
    Verify(verify::VerifyArgs),
    /// Verify a directory of PUP files against the LV2 archive.
    VerifyPups(verify_pups::VerifyPupsArgs),
    /// Refresh the operator-local LV2 kernel coverage report under
    /// `<store>/.cellgov/firmware-kernel-coverage.json`.
    Kernels(kernels::KernelsArgs),
    /// Remove an installed firmware version.
    Uninstall(uninstall::UninstallArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[
    install::EXAMPLES,
    list::EXAMPLES,
    show::EXAMPLES,
    verify::EXAMPLES,
    verify_pups::EXAMPLES,
    kernels::EXAMPLES,
    uninstall::EXAMPLES,
];

impl FirmwareCommand {
    /// The `--output` of the verb, if the verb has one.
    pub(crate) fn store_output(&self) -> Option<&VfsOutput> {
        match self {
            Self::Install(args) => Some(&args.output),
            Self::List(_)
            | Self::Show(_)
            | Self::Verify(_)
            | Self::VerifyPups(_)
            | Self::Kernels(_)
            | Self::Uninstall(_) => None,
        }
    }
}

impl ReadsGlobals for FirmwareCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Install(args) => args.globals_read(),
            Self::List(args) => args.globals_read(),
            Self::Show(args) => args.globals_read(),
            Self::Verify(args) => args.globals_read(),
            Self::VerifyPups(args) => args.globals_read(),
            Self::Kernels(args) => args.globals_read(),
            Self::Uninstall(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &FirmwareCommand,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        FirmwareCommand::Install(args) => install::run(args, globals),
        FirmwareCommand::List(args) => list::run(args, globals),
        FirmwareCommand::Show(args) => show::run(args, globals),
        FirmwareCommand::Verify(args) => verify::run(args, globals),
        FirmwareCommand::VerifyPups(args) => verify_pups::run(args, globals),
        FirmwareCommand::Kernels(args) => kernels::run(args, globals),
        FirmwareCommand::Uninstall(args) => uninstall::run(args, globals),
    }
}

#[cfg(test)]
#[path = "tests/report_tests.rs"]
mod report_tests;
