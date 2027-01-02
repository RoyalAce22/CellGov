//! `cellgov ps3 run`.

use runner_ps3::cli::{Command as RunnerCommand, Verb};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

use super::runner::{self, RunnerVerb, EXIT_CODES};
use super::target::TargetArgs;

pub(super) const EXAMPLES: Examples = Examples {
    path: "ps3 run",
    lines: &[
        "cellgov ps3 run --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml",
    ],
};

/// `cellgov ps3 run`
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct RunArgs {
    #[command(flatten)]
    pub target: TargetArgs,
    /// The wait between polls for the result, in milliseconds
    /// (default: 500).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..))]
    pub poll_ms: Option<u64>,
    /// Wait for a hot console to cool below the profiles file's floor
    /// instead of refusing.
    #[arg(long)]
    pub wait_cool: bool,
}

impl ReadsGlobals for RunArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::No,
            format: Reads::Yes,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

impl RunnerVerb for RunArgs {
    fn set(&self, out: &mut RunnerCommand) {
        out.verb = Some(Verb::Run);
        self.target.set(out);
        out.poll_ms = self.poll_ms;
        out.wait_cool = self.wait_cool;
    }
}

pub(super) fn run(args: &RunArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    runner::execute(args, globals)
}
