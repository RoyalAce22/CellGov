//! `cellgov ps3 deploy`.

use runner_ps3::cli::{Command as RunnerCommand, Verb};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

use super::runner::{self, RunnerVerb, EXIT_CODES};
use super::target::TargetArgs;

pub(super) const EXAMPLES: Examples = Examples {
    path: "ps3 deploy",
    lines: &[
        "cellgov ps3 deploy --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml",
    ],
};

/// `cellgov ps3 deploy`
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct DeployArgs {
    #[command(flatten)]
    pub target: TargetArgs,
    /// Empty an occupied game directory before the deploy; asks first, and
    /// --yes answers.
    #[arg(long)]
    pub reclaim: bool,
    /// Wait for a hot console to cool below the profiles file's floor
    /// instead of refusing.
    #[arg(long)]
    pub wait_cool: bool,
}

impl ReadsGlobals for DeployArgs {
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

impl RunnerVerb for DeployArgs {
    fn set(&self, out: &mut RunnerCommand) {
        out.verb = Some(Verb::Deploy);
        self.target.set(out);
        out.reclaim = self.reclaim;
        out.wait_cool = self.wait_cool;
    }
}

pub(super) fn run(args: &DeployArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    runner::execute(args, globals)
}
