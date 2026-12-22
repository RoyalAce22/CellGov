//! The exhaustive PPU decoder census and the merge of its shards.

use std::sync::mpsc;
use std::time::Instant;

use cellgov_fuzz::decode_census::{
    census_share, census_workers, merge, CensusShareError, DecodeCensusArtifact, DecodeCensusError,
};
use cellgov_fuzz::raw_decode::RawDecodeDomain;

use super::entry::{reports_progress, worker_count, write_stdout};
use super::error::FuzzCliError;
use super::outcome::{render_census_progress, render_census_summary, CensusSummary};
use crate::cli::exit::CommandExitCode;
use crate::cli::parse::{FuzzCensusArgs, FuzzCensusMergeArgs};

/// Words in the whole 32-bit instruction space.
const FULL_SPACE_WORDS: u64 = 1 << 32;

pub(super) fn run_census(
    args: &FuzzCensusArgs,
    quiet: bool,
) -> Result<CommandExitCode, FuzzCliError> {
    let workers = worker_count(args.workers)?;
    // Report an invalid interval as a census error.
    let domain = args
        .scope
        .domain(args.full)?
        .map_err(DecodeCensusError::Domain)?;
    let started = Instant::now();
    let progress = reports_progress(args.progress, quiet);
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

pub(super) fn run_census_merge(
    args: &FuzzCensusMergeArgs,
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

fn finish(
    artifact: DecodeCensusArtifact,
    command: &'static str,
    elapsed_seconds: u64,
    output: Option<&std::path::Path>,
) -> Result<CommandExitCode, FuzzCliError> {
    let summary = CensusSummary {
        command,
        words: artifact.domain.count,
        classes: artifact.classes,
        primary_zero_decoded: artifact.primary_zero_decoded(),
        findings: artifact.findings(),
        elapsed_seconds,
        output: output.map(std::path::Path::to_path_buf),
    };
    let json = serde_json::to_string_pretty(&artifact)?;
    if let Some(path) = output {
        std::fs::write(path, json).map_err(|source| FuzzCliError::Write {
            path: path.to_path_buf(),
            source,
        })?;
        write_stdout(&render_census_summary(&summary))?;
    } else {
        write_stdout(&json)?;
        write_stdout("\n")?;
    }
    Ok(summary.exit_code())
}
