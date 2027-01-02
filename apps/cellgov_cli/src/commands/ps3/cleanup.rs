//! `cellgov ps3 cleanup`.

use runner_ps3::cli::{Command as RunnerCommand, Verb};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

use super::runner::{self, RunnerVerb, EXIT_CODES};
use super::target::TargetArgs;

pub(super) const EXAMPLES: Examples = Examples {
    path: "ps3 cleanup",
    lines: &[
        "cellgov ps3 cleanup --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml",
    ],
};

/// `cellgov ps3 cleanup`
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct CleanupArgs {
    #[command(flatten)]
    pub target: TargetArgs,
}

impl ReadsGlobals for CleanupArgs {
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

impl RunnerVerb for CleanupArgs {
    fn set(&self, out: &mut RunnerCommand) {
        out.verb = Some(Verb::Cleanup);
        self.target.set(out);
    }
}

pub(super) fn run(args: &CleanupArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    runner::execute(args, globals)
}
