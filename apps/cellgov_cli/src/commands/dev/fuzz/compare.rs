//! `cellgov dev fuzz compare`.

use std::path::PathBuf;

use clap::Args;

use cellgov_fuzz::evaluation::compare;

use super::error::FuzzCliError;
use super::evaluation_file::read_results;
use super::host::write_stdout;
use super::outcome::{comparison_exit_code, render_comparison};
use crate::cli::exit::CommandExitCode;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The outcomes `dev fuzz compare` has beyond the shared 0-5 contract.
pub(super) const COMPARE_EXIT_CODES: &str = "Exit codes particular to this command:
  1   the shared failed-operation status when a stored evaluation could
      not be read or is not a complete evaluation
  16  the candidate regressed a validity or coverage metric against the
      baseline
  141 stdout was closed by a downstream reader";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz compare",
    lines: &["cellgov dev fuzz compare --baseline baseline.json --candidate candidate.json"],
};

/// Two stored evaluations to rank.
#[derive(Debug, Args)]
#[command(after_help = COMPARE_EXIT_CODES)]
pub(crate) struct FuzzCompareArgs {
    /// Stored evaluation to rank the candidate against.
    #[arg(long, value_name = "PATH")]
    pub baseline: PathBuf,
    /// Stored evaluation under review.
    #[arg(long, value_name = "PATH")]
    pub candidate: PathBuf,
}

impl ReadsGlobals for FuzzCompareArgs {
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

pub(super) fn run(
    args: &FuzzCompareArgs,
    _globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    let baseline = read_results(&args.baseline)?;
    let candidate = read_results(&args.candidate)?;
    let comparison = compare(&baseline, &candidate)?;
    write_stdout(&render_comparison(&comparison))?;
    Ok(comparison_exit_code(comparison.verdict()))
}
