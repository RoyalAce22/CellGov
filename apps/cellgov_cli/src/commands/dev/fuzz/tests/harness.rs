//! Runs a parsed `dev fuzz` command under the globals of an in-process
//! test.

use super::{FuzzArgs, FuzzCliError};
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, OutputFormat};

/// Tests disable progress so they can share a process with one render thread slot.
pub(super) const TEST_GLOBALS: Globals = Globals {
    vfs_root: None,
    format: OutputFormat::Human,
    quiet: false,
    verbose: false,
    no_color: false,
    no_progress: true,
    force_ansi: false,
    no_input: false,
    yes: false,
};

pub(super) fn run(args: &FuzzArgs) -> Result<CommandExitCode, CommandError> {
    super::run(args, &TEST_GLOBALS)
}

pub(super) fn run_inner(args: &FuzzArgs) -> Result<CommandExitCode, FuzzCliError> {
    run_inner_with(args, &TEST_GLOBALS)
}

pub(super) fn run_inner_with(
    args: &FuzzArgs,
    globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    super::run_verb(&args.command, globals)
}
