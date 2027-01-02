//! `cellgov dev fuzz raw`: raw decoder scans.

use std::path::PathBuf;
use std::time::Instant;

use clap::{Args, ValueEnum};

use cellgov_fuzz::raw_decode::{
    scan_raw_decoder_with, RawDecoder, RawScanHost, MAX_RAW_DECODE_CHUNK,
    MAX_RAW_DECODE_PANIC_SAMPLES,
};

use super::error::FuzzCliError;
use super::host::{deadline, reports_progress, worker_count, write_stdout};
use super::options::FuzzReduction;
use super::outcome::{render_raw_progress, render_raw_summary, RawSummary};
use super::word_scope::WordScopeArgs;
use crate::cli::exit::CommandExitCode;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The outcomes `dev fuzz raw` has beyond the shared 0-5 contract.
pub(super) const RAW_EXIT_CODES: &str = "Exit codes particular to this command:
  1   the decoder panicked on at least one word; also the shared
      failed-operation status when --output could not be written or the
      sweep failed before its words were classified
  10  the scan ended on --deadline-ms or --cancel-after before every
      word ran, with no panic
  141 stdout was closed by a downstream reader";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz raw",
    lines: &[
        "cellgov dev fuzz raw ppu --count 65536 --output ppu-bounded.json",
        "cellgov dev fuzz raw spu --full --shard 0 --shards 16 --output spu-shard0.json",
    ],
};

/// Settings for a bounded or explicitly sharded raw decoder scan.
#[derive(Debug, Args)]
#[command(after_help = RAW_EXIT_CODES)]
#[command(group = clap::ArgGroup::new("scan-scope").required(true).args(["full", "count"]))]
pub(crate) struct FuzzRawArgs {
    /// Decoder whose outcomes to classify.
    #[arg(value_enum)]
    pub decoder: FuzzRawDecoder,
    /// Scan one shard of the full 32-bit word space.
    #[arg(long, conflicts_with = "count")]
    pub full: bool,
    #[command(flatten)]
    pub scope: WordScopeArgs,
    /// Maximum words per finite-domain batch.
    #[arg(long, default_value_t = cellgov_fuzz::raw_decode::MAX_RAW_DECODE_CHUNK)]
    pub chunk_size: usize,
    /// Host worker count; defaults to available parallelism.
    #[arg(long)]
    pub workers: Option<usize>,
    /// Stop at this deterministic word offset.
    #[arg(long)]
    pub cancel_after: Option<u64>,
    /// Host deadline in milliseconds. The engine checks it between bounded batches.
    #[arg(long)]
    pub deadline_ms: Option<u64>,
    /// Report bounded progress after each batch.
    #[arg(long)]
    pub progress: bool,
    /// Maximum detailed target panic records.
    #[arg(long, default_value_t = cellgov_fuzz::raw_decode::MAX_RAW_DECODE_PANIC_SAMPLES)]
    pub finding_limit: usize,
    /// Write the versioned JSON result here.
    #[arg(long, value_name = "PATH")]
    pub output: Option<PathBuf>,
    /// Request a same-class reduced case.
    #[arg(long, value_enum, default_value_t = FuzzReduction::None)]
    pub reduction: FuzzReduction,
}

/// Decoder selected for a raw-word scan.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum FuzzRawDecoder {
    /// PowerPC decoder.
    Ppu,
    /// Synergistic-processor decoder.
    Spu,
}

impl ReadsGlobals for FuzzRawArgs {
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

pub(super) fn run(args: &FuzzRawArgs, globals: &Globals) -> Result<CommandExitCode, FuzzCliError> {
    if !matches!(args.reduction, FuzzReduction::None) {
        return Err(FuzzCliError::ReductionUnavailable);
    }
    if args.finding_limit != MAX_RAW_DECODE_PANIC_SAMPLES {
        return Err(FuzzCliError::RawFindingLimit);
    }
    if args.chunk_size == 0 || args.chunk_size > MAX_RAW_DECODE_CHUNK {
        return Err(FuzzCliError::Invalid(
            "chunk-size is outside the bounded scan limit",
        ));
    }
    let workers = worker_count(args.workers)?;
    let timeout = deadline(args.deadline_ms)?;
    let decoder = match args.decoder {
        FuzzRawDecoder::Ppu => RawDecoder::Ppu,
        FuzzRawDecoder::Spu => RawDecoder::Spu,
    };
    let domain = args.scope.domain(args.full)??;
    let limit = args.cancel_after.unwrap_or(domain.count);
    if limit > domain.count {
        return Err(FuzzCliError::Invalid(
            "cancel-after exceeds the selected range",
        ));
    }
    let mut host = ScanHost {
        start: Instant::now(),
        timeout,
        progress: reports_progress(args.progress, globals.quiet),
        domain_count: domain.count,
    };
    let artifact = scan_raw_decoder_with(
        decoder,
        domain,
        args.chunk_size,
        workers,
        args.cancel_after,
        &mut host,
    )?;
    let json = serde_json::to_string_pretty(&artifact)?;
    let summary = RawSummary {
        decoder,
        status: artifact.status,
        processed: artifact.processed,
        domain: domain.count,
        accepted: artifact.accepted,
        refused: artifact.refused,
        panics: artifact.panics,
        disagreements: artifact.disagreements,
        output: args.output.clone(),
    };
    if let Some(path) = &args.output {
        std::fs::write(path, json).map_err(|source| FuzzCliError::Write {
            path: path.clone(),
            source,
        })?;
        write_stdout(&render_raw_summary(&summary))?;
    } else {
        write_stdout(&json)?;
        write_stdout("\n")?;
    }
    Ok(summary.exit_code())
}

/// The deadline and progress lines a raw scan runs under.
struct ScanHost {
    start: Instant,
    timeout: Option<std::time::Duration>,
    progress: bool,
    domain_count: u64,
}

impl RawScanHost for ScanHost {
    fn expired(&self) -> bool {
        self.timeout
            .is_some_and(|bound| self.start.elapsed() >= bound)
    }

    fn scanned(&mut self, processed: u64) {
        if self.progress {
            eprintln!("{}", render_raw_progress(processed, self.domain_count));
        }
    }
}
