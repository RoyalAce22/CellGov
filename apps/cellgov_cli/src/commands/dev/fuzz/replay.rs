//! `cellgov dev fuzz replay`: exact replay of one stored finding.

use std::path::PathBuf;

use clap::Args;

use cellgov_fuzz::artifact::{ArtifactReplayError, FuzzFindingArtifact};
use cellgov_fuzz::report::Finding;

use super::error::FuzzCliError;
use super::host::write_stdout;
use super::outcome::{render_replay_outcome, ReplayOutcome};
use crate::cli::exit::CommandExitCode;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The outcomes `dev fuzz replay` has beyond the shared 0-5 contract.
pub(super) const REPLAY_EXIT_CODES: &str = "Exit codes particular to this command:
  1   the stored finding reproduced; also the shared failed-operation
      status when --artifact could not be read or its independent
      reference no longer matched
  12  the engine failed inside the harness rather than the target
  15  the stored case no longer reproduces its finding
  141 stdout was closed by a downstream reader";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz replay",
    lines: &[
        "cellgov dev fuzz replay --artifact target/fuzz-findings/finding.json",
        "cellgov dev fuzz replay --artifact target/fuzz-findings/finding.json --reduced",
    ],
};

/// Exact replay of one stored finding artifact.
#[derive(Debug, Args)]
#[command(after_help = REPLAY_EXIT_CODES)]
pub(crate) struct FuzzReplayArgs {
    /// Versioned finding JSON to replay.
    #[arg(long, value_name = "PATH")]
    pub artifact: PathBuf,
    /// Replay the recorded reduced case instead of the original.
    #[arg(long)]
    pub reduced: bool,
}

impl ReadsGlobals for FuzzReplayArgs {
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
    args: &FuzzReplayArgs,
    _globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    run_replay_with(args, |artifact| {
        if args.reduced {
            artifact.replay_reduced()
        } else {
            artifact.replay()
        }
    })
}

pub(super) fn run_replay_with(
    args: &FuzzReplayArgs,
    replay: impl FnOnce(&FuzzFindingArtifact) -> Result<Finding, ArtifactReplayError>,
) -> Result<CommandExitCode, FuzzCliError> {
    let json = std::fs::read_to_string(&args.artifact).map_err(|source| FuzzCliError::Read {
        what: "artifact",
        path: args.artifact.clone(),
        source,
    })?;
    let artifact = FuzzFindingArtifact::parse_json(&json)?;
    let finding = replay(&artifact)?;
    let outcome = ReplayOutcome {
        case_index: finding.replay.case_index,
        reduced: args.reduced,
        finding_kind: format!("{:?}", finding.kind),
        fingerprint: artifact.fingerprint,
        words: finding.original_words,
    };
    write_stdout(&render_replay_outcome(&outcome))?;
    Ok(outcome.exit_code())
}
