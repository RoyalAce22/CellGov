//! `cellgov ps3 capture`.

use std::path::PathBuf;

use runner_ps3::cli::{Command as RunnerCommand, Verb};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

use super::runner::{self, RunnerVerb, EXIT_CODES};
use super::target::TargetArgs;

pub(super) const EXAMPLES: Examples = Examples {
    path: "ps3 capture",
    lines: &[
        "cellgov ps3 capture --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml --harness-revision 0123abcd",
    ],
};

/// `cellgov ps3 capture`
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct CaptureArgs {
    #[command(flatten)]
    pub target: TargetArgs,
    /// The harness revision the capture records; the runner reads no git.
    #[arg(long, value_name = "SHA")]
    pub harness_revision: String,
    /// The capture directory (default: ps3/PROFILE/ beside the manifest,
    /// and ps3/PROFILE/CASE/ for a family case).
    #[arg(long, value_name = "DIR")]
    pub out: Option<PathBuf>,
    /// The wait between polls for the result, in milliseconds
    /// (default: 500).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..))]
    pub poll_ms: Option<u64>,
    /// Empty an occupied game directory before the deploy; asks first, and
    /// --yes answers.
    #[arg(long)]
    pub reclaim: bool,
    /// Leave the package on the console after the capture.
    #[arg(long)]
    pub keep_deployed: bool,
    /// Replace a committed capture; needs --reason.
    #[arg(long, requires = "reason")]
    pub recapture: bool,
    /// Why this capture replaces the committed one; the provenance records it.
    #[arg(long, value_name = "TEXT", requires = "recapture")]
    pub reason: Option<String>,
    /// Wait for a hot console to cool below the profiles file's floor
    /// instead of refusing.
    #[arg(long)]
    pub wait_cool: bool,
}

impl ReadsGlobals for CaptureArgs {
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

impl RunnerVerb for CaptureArgs {
    fn set(&self, out: &mut RunnerCommand) {
        out.verb = Some(Verb::Capture);
        self.target.set(out);
        out.harness_revision = Some(self.harness_revision.clone());
        out.out = self.out.clone();
        out.poll_ms = self.poll_ms;
        out.reclaim = self.reclaim;
        out.keep_deployed = self.keep_deployed;
        out.recapture = self.recapture;
        out.reason = self.reason.clone();
        out.wait_cool = self.wait_cool;
    }
}

pub(super) fn run(args: &CaptureArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    runner::execute(args, globals)
}
