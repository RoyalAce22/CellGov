//! `cellgov boot`: boot a title through the deterministic runtime.

mod args;
mod bench;
mod bench_once;
mod measure;
mod run;

pub(crate) use args::{override_flags, BootLogArgs, BootSelection, GuestOutputArgs, TitleSelector};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

/// `cellgov boot ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum BootCommand {
    /// Boot a title and report where it stopped.
    Run(Box<run::RunArgs>),
    /// Boot a title several times and gate the set against its anchor.
    Bench(Box<bench::BenchGateArgs>),
    /// One bench measurement, with no run set around it and no anchor
    /// gate.
    BenchOnce(Box<bench_once::BenchOnceArgs>),
}

pub(crate) const EXAMPLES: &[Examples] = &[run::EXAMPLES, bench::EXAMPLES, bench_once::EXAMPLES];

impl ReadsGlobals for BootCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Run(args) => args.globals_read(),
            Self::Bench(args) => args.globals_read(),
            Self::BenchOnce(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &BootCommand,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        BootCommand::Run(args) => run::run(args, globals),
        BootCommand::Bench(args) => bench::run(args, globals),
        BootCommand::BenchOnce(args) => bench_once::run(args, globals),
    }
}
