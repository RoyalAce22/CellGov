//! `cellgov dev fuzz census-merge`: the merge of decoder census shards.

use std::path::PathBuf;
use std::time::Instant;

use clap::Args;

use cellgov_fuzz::decode_census::{merge, DecodeCensusArtifact};

use super::census_report::finish;
use super::error::FuzzCliError;
use crate::cli::exit::CommandExitCode;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The outcomes `dev fuzz census-merge` has beyond the shared 0-5 contract.
const CENSUS_MERGE_EXIT_CODES: &str = "Exit codes particular to this command:
  1   the merged census holds a finding; also the shared failed-operation
      status when an input could not be read or parsed, carries a foreign
      schema version or inconsistent counts, the inputs do not tile one
      contiguous interval, --full found a shard missing at either end,
      or --output could not be written
  141 stdout was closed by a downstream reader";

/// Words in the whole 32-bit instruction space.
const FULL_SPACE_WORDS: u64 = 1 << 32;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz census-merge",
    lines: &[
        "cellgov dev fuzz census-merge census-shard0.json census-shard1.json --output census.json",
        "cellgov dev fuzz census-merge --full census-shard*.json --output census.json",
    ],
};

/// Settings for merging census shards.
#[derive(Debug, Args)]
#[command(after_help = CENSUS_MERGE_EXIT_CODES)]
pub(crate) struct FuzzCensusMergeArgs {
    /// Versioned census results that tile one contiguous word interval.
    #[arg(required = true, value_name = "PATH")]
    pub inputs: Vec<PathBuf>,
    /// Refuse a merged interval that does not cover the whole 32-bit word space.
    #[arg(long)]
    pub full: bool,
    /// Write the merged JSON result here.
    #[arg(long, value_name = "PATH")]
    pub output: Option<PathBuf>,
}

impl ReadsGlobals for FuzzCensusMergeArgs {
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
    args: &FuzzCensusMergeArgs,
    _globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    let started = Instant::now();
    let mut parts = Vec::with_capacity(args.inputs.len());
    for path in &args.inputs {
        let json = std::fs::read_to_string(path).map_err(|source| FuzzCliError::Read {
            what: "census",
            path: path.clone(),
            source,
        })?;
        parts.push(DecodeCensusArtifact::parse_json(&json)?);
    }
    let artifact = merge(&parts)?;
    // A merge over files has no expected interval of its own: a lost
    // first or last shard tiles into a shorter interval that merge()
    // cannot see. The full-space request supplies the expectation.
    if args.full && (artifact.domain.first != 0 || artifact.domain.count != FULL_SPACE_WORDS) {
        return Err(FuzzCliError::CensusIncomplete {
            first: artifact.domain.first,
            count: artifact.domain.count,
        });
    }
    finish(
        artifact,
        "fuzz census-merge",
        started.elapsed().as_secs(),
        args.output.as_deref(),
    )
}
