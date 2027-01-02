//! `cellgov dev fuzz census`: the exhaustive PPU decoder census.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Instant;

use clap::Args;

use cellgov_fuzz::decode_census::{
    census_share, census_workers, merge, CensusShareError, DecodeCensusArtifact, DecodeCensusError,
};
use cellgov_fuzz::raw_decode::RawDecodeDomain;

use super::census_report::finish;
use super::error::FuzzCliError;
use super::host::{reports_progress, worker_count};
use super::outcome::render_census_progress;
use super::word_scope::WordScopeArgs;
use crate::cli::exit::CommandExitCode;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The outcomes `dev fuzz census` has beyond the shared 0-5 contract.
const CENSUS_EXIT_CODES: &str = "Exit codes particular to this command:
  1   a word broke a census property: a decoded word did not round-trip
      through the encoder, a rejection named a mnemonic outside the gap
      tables, a word under primary opcode 0 decoded, or the decoder
      panicked; also the shared failed-operation status when --output
      could not be written or a worker failed
  141 stdout was closed by a downstream reader";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz census",
    lines: &[
        "cellgov dev fuzz census --start 0x7c000000 --count 1048576 --output census-bounded.json",
        "cellgov dev fuzz census --full --shard 0 --shards 16 --output census-shard0.json",
    ],
};

/// Settings for a bounded or sharded PPU decoder census.
///
/// Use `--workers` and `--shards` to split the full 32-bit scan.
#[derive(Debug, Args)]
#[command(after_help = CENSUS_EXIT_CODES)]
#[command(group = clap::ArgGroup::new("census-scope").required(true).args(["full", "count"]))]
pub(crate) struct FuzzCensusArgs {
    /// Cover one shard of the full 32-bit word space.
    #[arg(long, conflicts_with = "count")]
    pub full: bool,
    #[command(flatten)]
    pub scope: WordScopeArgs,
    /// Host worker count; defaults to available parallelism.
    #[arg(long)]
    pub workers: Option<usize>,
    /// Report progress after each bounded batch.
    #[arg(long)]
    pub progress: bool,
    /// Write the versioned JSON result here.
    #[arg(long, value_name = "PATH")]
    pub output: Option<PathBuf>,
}

impl ReadsGlobals for FuzzCensusArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::No,
            format: Reads::No,
            quiet: Reads::only_with(self.progress, "--progress"),
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

pub(super) fn run(
    args: &FuzzCensusArgs,
    globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    let workers = worker_count(args.workers)?;
    let domain = args
        .scope
        .domain(args.full)?
        .map_err(DecodeCensusError::Domain)?;
    let started = Instant::now();
    let progress = reports_progress(args.progress, globals.quiet);
    let parts = classify_in_parallel(domain, workers, progress)?;
    let artifact = merge(&parts)?;
    finish(
        artifact,
        "fuzz census",
        started.elapsed().as_secs(),
        args.output.as_deref(),
    )
}

/// The merged result is independent of the number of worker threads.
fn classify_in_parallel(
    domain: RawDecodeDomain,
    workers: usize,
    progress: bool,
) -> Result<Vec<DecodeCensusArtifact>, FuzzCliError> {
    let total = domain.count;
    let active_workers = census_workers(domain, workers);
    let (sender, receiver) = mpsc::channel::<u64>();
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(active_workers);
        let mut spawn_error = None;
        for worker in 0..active_workers {
            let sender = sender.clone();
            let job = move || -> Result<Vec<DecodeCensusArtifact>, FuzzCliError> {
                census_share(domain, active_workers, worker, |count| {
                    sender.send(count).is_ok()
                })
                .map_err(|error| match error {
                    CensusShareError::Partition(source) => FuzzCliError::CensusPartition(source),
                    CensusShareError::OffsetOverflow => FuzzCliError::CensusOffsetOverflow,
                    CensusShareError::Domain(source) => FuzzCliError::Raw(source),
                    CensusShareError::Census(source) => FuzzCliError::Census(source),
                    CensusShareError::ProgressClosed => FuzzCliError::CensusProgressClosed,
                })
            };
            match std::thread::Builder::new().spawn_scoped(scope, job) {
                Ok(handle) => handles.push(handle),
                Err(source) => {
                    spawn_error = Some(source);
                    break;
                }
            }
        }
        drop(sender);
        let mut done = 0u64;
        for count in receiver {
            done += count;
            if progress {
                eprintln!("{}", render_census_progress(done, total));
            }
        }
        // Join every handle explicitly so a worker panic becomes a typed error.
        let mut parts = Vec::new();
        let mut worker_error = None;
        let mut worker_panicked = false;
        for handle in handles {
            match handle.join() {
                Ok(Ok(worker_parts)) => parts.extend(worker_parts),
                Ok(Err(error)) => {
                    worker_error.get_or_insert(error);
                }
                Err(_) => worker_panicked = true,
            }
        }
        if worker_panicked {
            Err(FuzzCliError::WorkerPanic)
        } else if let Some(error) = worker_error {
            Err(error)
        } else if let Some(source) = spawn_error {
            Err(FuzzCliError::WorkerSpawn(source))
        } else {
            Ok(parts)
        }
    })
}
