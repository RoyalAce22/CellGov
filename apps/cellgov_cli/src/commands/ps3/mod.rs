//! `cellgov ps3`: run a microtest on a retail PS3.

mod capture;
mod cleanup;
mod convert;
mod deploy;
mod fetch;
mod peek;
mod run;
mod runner;
mod status;
mod target;
mod unlock;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

/// `cellgov ps3 ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum Ps3Command {
    /// Read the console's identity and check it against the claimed profile.
    Status(status::StatusArgs),
    /// Copy a packaged microtest to the console.
    Deploy(deploy::DeployArgs),
    /// Start the deployed test and wait for its result.
    Run(run::RunArgs),
    /// Copy the result file to this machine.
    Fetch(fetch::FetchArgs),
    /// Remove the package and the result from the console.
    Cleanup(cleanup::CleanupArgs),
    /// Deploy, run, fetch and clean up, writing a committed capture.
    Capture(capture::CaptureArgs),
    /// Convert a fetched frame into an observation, offline.
    Convert(convert::ConvertArgs),
    /// Remove a stale lease on a console.
    Unlock(unlock::UnlockArgs),
    /// Read words of console memory through webMAN's peek pages, as TSV.
    Peek(peek::PeekArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[
    status::EXAMPLES,
    deploy::EXAMPLES,
    run::EXAMPLES,
    fetch::EXAMPLES,
    cleanup::EXAMPLES,
    capture::EXAMPLES,
    convert::EXAMPLES,
    unlock::EXAMPLES,
    peek::EXAMPLES,
];

impl ReadsGlobals for Ps3Command {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Status(args) => args.globals_read(),
            Self::Deploy(args) => args.globals_read(),
            Self::Run(args) => args.globals_read(),
            Self::Fetch(args) => args.globals_read(),
            Self::Cleanup(args) => args.globals_read(),
            Self::Capture(args) => args.globals_read(),
            Self::Convert(args) => args.globals_read(),
            Self::Unlock(args) => args.globals_read(),
            Self::Peek(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &Ps3Command,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        Ps3Command::Status(args) => status::run(args, globals),
        Ps3Command::Deploy(args) => deploy::run(args, globals),
        Ps3Command::Run(args) => run::run(args, globals),
        Ps3Command::Fetch(args) => fetch::run(args, globals),
        Ps3Command::Cleanup(args) => cleanup::run(args, globals),
        Ps3Command::Capture(args) => capture::run(args, globals),
        Ps3Command::Convert(args) => convert::run(args, globals),
        Ps3Command::Unlock(args) => unlock::run(args, globals),
        Ps3Command::Peek(args) => peek::run(args, globals),
    }
}
