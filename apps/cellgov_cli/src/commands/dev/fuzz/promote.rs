//! `cellgov dev fuzz promote`.

use std::path::PathBuf;

use clap::{Args, ValueEnum};

use cellgov_fuzz::artifact::FuzzFindingArtifact;
use cellgov_fuzz::regression::{self, RegressionProfile};

use super::error::FuzzCliError;
use super::host::write_stdout;
use super::outcome::render_promotion;
use crate::cli::exit::CommandExitCode;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The outcomes `dev fuzz promote` has beyond the shared 0-5 contract.
pub(super) const PROMOTE_EXIT_CODES: &str = "Exit codes particular to this command:
  1   the artifact could not be read, the regression directory could not
      be loaded or written, the artifact is not minimized, or the finding
      or name is already promoted
  141 stdout was closed by a downstream reader";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz promote",
    lines: &[
        "cellgov dev fuzz promote --artifact target/fuzz-smoke/ppu-instruction-raw-words-3-0.json --regressions crates/cellgov_fuzz/regressions --name ppu-sthu-ra-zero --summary sthu-with-RA=0-trips-the-invalid-form-invariant --profile debug",
    ],
};

/// Settings for the promotion of one finding.
#[derive(Debug, Args)]
#[command(after_help = PROMOTE_EXIT_CODES)]
pub(crate) struct FuzzPromoteArgs {
    /// Minimized finding artifact to promote.
    #[arg(long, value_name = "PATH")]
    pub artifact: PathBuf,
    /// Regression directory that receives the artifact and the manifest entry.
    #[arg(long, value_name = "DIR")]
    pub regressions: PathBuf,
    /// Name of the regression: lowercase letters, digits, '-' and '_'.
    #[arg(long)]
    pub name: String,
    /// What the finding is, in one sentence.
    #[arg(long)]
    pub summary: String,
    /// Build profile the finding reproduces in.
    #[arg(long, value_enum, default_value_t = FuzzRegressionProfile::Both)]
    pub profile: FuzzRegressionProfile,
}

/// Build profile a promoted finding reproduces in.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum FuzzRegressionProfile {
    /// Debug and release builds alike.
    Both,
    /// Debug builds only.
    Debug,
    /// Release builds only.
    Release,
}

impl ReadsGlobals for FuzzPromoteArgs {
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

/// Promotes one stored artifact into a regression directory as open.
pub(super) fn run(
    args: &FuzzPromoteArgs,
    _globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    let json = std::fs::read_to_string(&args.artifact).map_err(|source| FuzzCliError::Read {
        what: "artifact",
        path: args.artifact.clone(),
        source,
    })?;
    let artifact = FuzzFindingArtifact::parse_json(&json)?;
    let profile = match args.profile {
        FuzzRegressionProfile::Both => RegressionProfile::Both,
        FuzzRegressionProfile::Debug => RegressionProfile::Debug,
        FuzzRegressionProfile::Release => RegressionProfile::Release,
    };
    let promoted = regression::promote(
        &args.regressions,
        &args.name,
        profile,
        &args.summary,
        &artifact,
    )?;
    write_stdout(&render_promotion(&promoted))?;
    Ok(CommandExitCode::SUCCESS)
}
