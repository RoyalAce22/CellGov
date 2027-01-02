//! `cellgov diff`: compare two runs.

mod compare;
mod diverge;
mod exit_status;
mod observations;
mod zoom;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

/// `cellgov diff ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum DiffCommand {
    /// Run a scenario or manifest and compare it against a baseline.
    Compare(compare::CompareArgs),
    /// Diff two saved observation JSONs.
    Observations(observations::ObservationsArgs),
    /// Report where two state captures first disagree.
    Diverge(diverge::DivergeArgs),
    /// Show one step's register-level diff between two zoom captures.
    Zoom(zoom::ZoomArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[
    compare::EXAMPLES,
    observations::EXAMPLES,
    diverge::EXAMPLES,
    zoom::EXAMPLES,
];

impl ReadsGlobals for DiffCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Compare(args) => args.globals_read(),
            Self::Observations(args) => args.globals_read(),
            Self::Diverge(args) => args.globals_read(),
            Self::Zoom(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &DiffCommand,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        DiffCommand::Compare(args) => compare::run(args, globals),
        DiffCommand::Observations(args) => observations::run(args, globals),
        DiffCommand::Diverge(args) => diverge::run(args, globals),
        DiffCommand::Zoom(args) => zoom::run(args, globals),
    }
}
