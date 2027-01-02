//! `cellgov ps3 fetch`.

use std::path::PathBuf;

use runner_ps3::cli::{Command as RunnerCommand, Verb};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

use super::runner::{self, RunnerVerb, EXIT_CODES};
use super::target::TargetArgs;

pub(super) const EXAMPLES: Examples = Examples {
    path: "ps3 fetch",
    lines: &[
        "cellgov ps3 fetch --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml --out frame.bin",
    ],
};

/// `cellgov ps3 fetch`
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct FetchArgs {
    #[command(flatten)]
    pub target: TargetArgs,
    /// Where to write the result file.
    #[arg(long, value_name = "FILE")]
    pub out: PathBuf,
    /// Wait for a hot console to cool below the profiles file's floor
    /// instead of refusing.
    #[arg(long)]
    pub wait_cool: bool,
}

impl ReadsGlobals for FetchArgs {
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

impl RunnerVerb for FetchArgs {
    fn set(&self, out: &mut RunnerCommand) {
        out.verb = Some(Verb::Fetch);
        self.target.set(out);
        out.out = Some(self.out.clone());
        out.wait_cool = self.wait_cool;
    }
}

pub(super) fn run(args: &FetchArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    runner::execute(args, globals)
}
