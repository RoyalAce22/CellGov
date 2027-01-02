//! `cellgov ps3 unlock`.

use runner_ps3::cli::{Command as RunnerCommand, Verb};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

use super::runner::{self, RunnerVerb, EXIT_CODES};

pub(super) const EXAMPLES: Examples = Examples {
    path: "ps3 unlock",
    lines: &["cellgov ps3 unlock --host 192.0.2.2"],
};

/// `cellgov ps3 unlock`
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct UnlockArgs {
    /// The console (default: CELLGOV_PS3_HOST).
    #[arg(long, value_name = "HOST")]
    pub host: Option<String>,
}

impl ReadsGlobals for UnlockArgs {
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

impl RunnerVerb for UnlockArgs {
    fn set(&self, out: &mut RunnerCommand) {
        out.verb = Some(Verb::Unlock);
        out.host = self.host.clone();
    }
}

pub(super) fn run(args: &UnlockArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    runner::execute(args, globals)
}
