//! `cellgov ps3 convert`.

use std::path::PathBuf;

use runner_ps3::cli::{Command as RunnerCommand, Verb};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

use super::runner::{self, RunnerVerb, EXIT_CODES};

pub(super) const EXAMPLES: Examples = Examples {
    path: "ps3 convert",
    lines: &[
        "cellgov ps3 convert --frame frame.bin --manifest my_probe/manifest.toml --profile my-console",
    ],
};

/// `cellgov ps3 convert`
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct ConvertArgs {
    /// The fetched CGOV frame.
    #[arg(long, value_name = "FILE")]
    pub frame: PathBuf,
    /// The microtest's manifest.toml.
    #[arg(long, value_name = "FILE")]
    pub manifest: PathBuf,
    /// The console profile the capture ran under (default:
    /// CELLGOV_PS3_PROFILE).
    #[arg(long, value_name = "NAME")]
    pub profile: Option<String>,
    /// The profiles file (default: tests/micro/console_profiles.toml under
    /// the workspace root).
    #[arg(long, value_name = "FILE")]
    pub profiles: Option<PathBuf>,
    /// Where to write the observation (default: stdout).
    #[arg(long, value_name = "FILE")]
    pub out: Option<PathBuf>,
}

impl ReadsGlobals for ConvertArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::No,
            format: Reads::No,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

impl RunnerVerb for ConvertArgs {
    fn set(&self, out: &mut RunnerCommand) {
        out.verb = Some(Verb::Convert);
        out.frame = Some(self.frame.clone());
        out.manifest = Some(self.manifest.clone());
        out.profile = self.profile.clone();
        out.profiles = self.profiles.clone();
        out.out = self.out.clone();
    }
}

pub(super) fn run(args: &ConvertArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    runner::execute(args, globals)
}
