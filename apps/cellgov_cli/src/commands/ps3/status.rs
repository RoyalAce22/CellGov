//! `cellgov ps3 status`.

use runner_ps3::cli::{Command as RunnerCommand, Verb};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

use super::runner::{self, RunnerVerb, EXIT_CODES};
use super::target::IdentityArgs;

pub(super) const EXAMPLES: Examples = Examples {
    path: "ps3 status",
    lines: &[
        "cellgov ps3 status --host 192.0.2.2 --profile my-console --model CECH-2001A --cfw EvilNAT --debugger none",
    ],
};

/// `cellgov ps3 status`
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct StatusArgs {
    #[command(flatten)]
    pub identity: IdentityArgs,
}

impl ReadsGlobals for StatusArgs {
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

impl RunnerVerb for StatusArgs {
    fn set(&self, out: &mut RunnerCommand) {
        out.verb = Some(Verb::Status);
        self.identity.set(out);
    }
}

pub(super) fn run(args: &StatusArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    runner::execute(args, globals)
}
