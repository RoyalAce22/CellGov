//! Generated interpreter campaigns: the host a `cellgov_fuzz` campaign
//! runs under -- worker threads, the batch deadline, the progress bar and
//! the failure lines -- and the summary it prints.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use clap::{Args, ValueEnum};

use cellgov_fuzz::artifact::ArtifactReference;
use cellgov_fuzz::runner::{
    run_campaign as run_plan, CampaignFailure, CampaignHost, CampaignPlan, CampaignRequest,
    WorkerFailure,
};
use cellgov_fuzz::{FuzzConfig, FuzzRun, FuzzTarget};
use cellgov_terminal::caps::{RenderFlags, RenderMode};
use cellgov_terminal::progress::{ProgressBar, ProgressSink};

use super::artifact::{read_reference, store_refusal};
use super::error::FuzzCliError;
use super::host::{requested_workers, write_stdout};
use super::options::{FuzzReduction, FuzzReductionPolicy, FuzzStrategy};
use super::outcome::{render_campaign_summary, CampaignExit, CampaignOutcome};
use crate::cli::exit::CommandExitCode;
use crate::cli::parse::{GlobalsRead, Reads, ReadsGlobals};
use crate::progress::FUZZ_CAMPAIGN_TASK;

/// The outcomes a generated campaign has beyond the shared 0-5 contract.
pub(super) const CAMPAIGN_EXIT_CODES: &str = "Exit codes particular to this command:
  0   every scheduled case ran, with or without findings; the summary
      line's outcome field says which, and each finding line names a
      replay
  1   the shared failed-operation status when --reference could not be
      read or disagreed with the interpreter, or a worker failed
  10  the range ended on --deadline-ms or --cancel-after before every
      case ran, findings or not
  11  every case ran and none was eligible for its check
  12  the engine failed inside the harness rather than the target
  13  a finding's artifact could not be stored; its evidence was printed
  14  a retained finding's reduction failed; its original case is stored
  141 stdout was closed by a downstream reader";

/// Selection for checks an engine performs.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum FuzzCheck {
    /// Run every check declared by the selected engine.
    All,
    /// Request an invariant-only run.
    Invariant,
    /// Request a metamorphic-only run.
    Metamorphic,
    /// Request an internal-path-only run.
    Paths,
}

/// Common settings for a generated interpreter campaign.
#[derive(Debug, Args)]
#[command(group = clap::ArgGroup::new("case-selection").args(["replay_case", "first"]))]
pub(crate) struct FuzzCampaignArgs {
    /// Serialized generator version required for exact replay.
    #[arg(long, default_value_t = cellgov_fuzz::CAMPAIGN_VERSION.0)]
    pub campaign_version: u32,
    /// Master deterministic seed.
    #[arg(long, default_value_t = 1)]
    pub seed: u64,
    /// First case index in a bounded range.
    #[arg(long, default_value_t = 0, conflicts_with = "replay_case")]
    pub first: u64,
    /// Number of case indices to consider.
    #[arg(long, default_value_t = 100, conflicts_with = "replay_case")]
    pub count: u64,
    /// Run exactly this original case index.
    #[arg(long, conflicts_with_all = ["first", "count", "shard", "shards"])]
    pub replay_case: Option<u64>,
    /// Zero-based deterministic shard index.
    #[arg(long, default_value_t = 0)]
    pub shard: u32,
    /// Number of deterministic shards.
    #[arg(long, default_value_t = 1)]
    pub shards: u32,
    /// Host worker count; defaults to available parallelism.
    #[arg(long)]
    pub workers: Option<usize>,
    /// Stop at this deterministic offset in the requested range.
    #[arg(long)]
    pub cancel_after: Option<u64>,
    /// Host deadline in milliseconds. The engine checks it between bounded batches.
    #[arg(long)]
    pub deadline_ms: Option<u64>,
    /// Show a progress bar on stderr; threshold lines when stderr is not a terminal.
    #[arg(long)]
    pub progress: bool,
    /// Maximum detailed findings to retain.
    #[arg(long, default_value_t = cellgov_fuzz::DEFAULT_MAX_FINDINGS)]
    pub finding_limit: u32,
    /// Number of words generated for each sequence case.
    #[arg(long)]
    pub sequence_words: Option<u32>,
    /// Generate typed instruction forms or raw decoder words.
    #[arg(long, value_enum, default_value_t = FuzzStrategy::Structured)]
    pub strategy: FuzzStrategy,
    /// Select checks from the chosen engine.
    #[arg(long, value_enum, default_value_t = FuzzCheck::All)]
    pub check: FuzzCheck,
    /// Optional versioned independent PPU or SPU reference artifact.
    #[arg(long, value_name = "PATH")]
    pub reference: Option<PathBuf>,
    /// Request reduction of retained findings.
    #[arg(long, value_enum, default_value_t = FuzzReduction::None)]
    pub reduction: FuzzReduction,
    /// Candidate selection policy for reduction.
    #[arg(long, value_enum, default_value_t = FuzzReductionPolicy::Deterministic)]
    pub reduction_policy: FuzzReductionPolicy,
    /// Maximum candidate evaluations spent on each finding.
    #[arg(long, default_value_t = cellgov_fuzz::reduce::DEFAULT_REDUCTION_BUDGET)]
    pub reduction_budget: u64,
    /// Directory that receives one versioned artifact per retained finding,
    /// and one counterexample fixture per sequence-relation finding.
    #[arg(long, value_name = "DIR", default_value = "target/fuzz-findings")]
    pub artifacts_dir: PathBuf,
}

impl ReadsGlobals for FuzzCampaignArgs {
    fn globals_read(&self) -> GlobalsRead {
        let bar = Reads::only_with(self.progress, "--progress");
        GlobalsRead {
            vfs_root: Reads::No,
            format: Reads::No,
            quiet: bar,
            verbose: Reads::No,
            force_ansi: bar,
        }
    }
}

/// The subcommand's name, as the progress bar labels the campaign.
pub(super) const fn campaign_label(target: FuzzTarget) -> &'static str {
    match target {
        FuzzTarget::PpuInstruction => "ppu-instruction",
        FuzzTarget::PpuSequence => "ppu-sequence",
        FuzzTarget::SpuInstruction => "spu-instruction",
        FuzzTarget::SpuSequence => "spu-sequence",
    }
}

/// Refuses a `--finding-limit` outside what an engine retains.
pub(super) fn check_finding_limit(limit: u32) -> Result<(), FuzzCliError> {
    if limit == 0 || limit > cellgov_fuzz::MAX_RETAINED_FINDINGS {
        return Err(FuzzCliError::FindingLimit);
    }
    Ok(())
}

/// A planned campaign and the host settings the library does not hold.
pub(super) struct PlannedCampaign {
    plan: CampaignPlan,
    timeout: Option<Duration>,
}

#[cfg(test)]
impl PlannedCampaign {
    pub(super) const fn limit(&self) -> u64 {
        self.plan.limit()
    }

    pub(super) const fn plan(&self) -> &CampaignPlan {
        &self.plan
    }
}

/// Builds a campaign plan before the CLI starts workers.
pub(super) fn plan_campaign(
    args: &FuzzCampaignArgs,
    target: FuzzTarget,
) -> Result<PlannedCampaign, FuzzCliError> {
    if !matches!(args.check, FuzzCheck::All) {
        return Err(FuzzCliError::CheckUnavailable);
    }
    // After the CLI checks `--check`, `CampaignRequest::plan` controls error precedence for its flags.
    let plan = CampaignRequest {
        target,
        campaign_version: args.campaign_version,
        seed: args.seed,
        strategy: args.strategy.into(),
        first: args.first,
        count: args.count,
        replay_case: args.replay_case,
        shard: args.shard,
        shards: args.shards,
        workers: requested_workers(args.workers),
        cancel_after: args.cancel_after,
        finding_limit: args.finding_limit,
        sequence_words: args.sequence_words,
        reduction: match args.reduction {
            FuzzReduction::None => None,
            FuzzReduction::OnFinding => Some(cellgov_fuzz::reduce::ReductionRequest {
                policy: args.reduction_policy.into(),
                budget: args.reduction_budget,
            }),
        },
        artifacts_dir: args.artifacts_dir.clone(),
        reference: ArtifactReference::Local,
        deadline_ms: args.deadline_ms,
        progress: args.progress,
    }
    .plan()?;
    let plan = match &args.reference {
        Some(path) => plan.with_reference(read_reference(path, target)?),
        None => plan,
    };
    Ok(PlannedCampaign {
        plan,
        timeout: args.deadline_ms.map(Duration::from_millis),
    })
}

/// The host a campaign runs under: worker threads, the deadline, the
/// progress bar, and the failure lines.
pub(super) struct CliHost<'a> {
    progress: &'a dyn ProgressSink,
    start: Instant,
    timeout: Option<Duration>,
    /// True while an in-place bar owns the terminal, so a stderr line
    /// waits in `diagnostics` until the bar is down. Otherwise the line
    /// prints at once: threshold lines interleave harmlessly, and an
    /// interrupt drops a held line.
    hold_diagnostics: bool,
    diagnostics: Vec<String>,
    /// The first artifact failure, which becomes the command's result.
    artifact_failure: Option<FuzzCliError>,
}

impl<'a> CliHost<'a> {
    pub(super) fn new(
        progress: &'a dyn ProgressSink,
        timeout: Option<Duration>,
        hold: bool,
    ) -> Self {
        Self {
            progress,
            start: Instant::now(),
            timeout,
            hold_diagnostics: hold,
            diagnostics: Vec::new(),
            artifact_failure: None,
        }
    }

    fn report(&mut self, line: String) {
        if self.hold_diagnostics {
            self.diagnostics.push(line);
        } else {
            eprintln!("{line}");
        }
    }

    fn artifact_failed(&mut self, error: FuzzCliError) {
        self.report(format!("fuzz: {error}"));
        if self.artifact_failure.is_none() {
            self.artifact_failure = Some(error);
        }
    }
}

#[cfg(test)]
impl CliHost<'_> {
    pub(super) fn held(&self) -> &[String] {
        &self.diagnostics
    }

    pub(super) fn report_line(&mut self, line: &str) {
        self.report(line.to_owned());
    }
}

impl CampaignHost for CliHost<'_> {
    fn expired(&self) -> bool {
        self.timeout
            .is_some_and(|bound| self.start.elapsed() >= bound)
    }

    fn run_batch(
        &mut self,
        target: FuzzTarget,
        configs: Vec<FuzzConfig>,
    ) -> Result<Vec<FuzzRun>, WorkerFailure> {
        run_workers(
            configs
                .into_iter()
                .map(|config| move || target.run(config))
                .collect(),
        )
    }

    fn planned(&mut self, cases: u64) {
        self.progress.totals(0, cases);
    }

    fn batch_started(&mut self, first: u64, count: u64, findings: u64) {
        self.progress
            .item_started(&batch_label(first, count, findings));
    }

    fn batch_finished(&mut self, count: u64) {
        self.progress.advanced(count);
    }

    fn failed(&mut self, failure: CampaignFailure) {
        match failure {
            CampaignFailure::Reduction { case_index, error } => self.report(format!(
                "fuzz: reduction of case {case_index} failed: {error}; original case kept"
            )),
            CampaignFailure::ArtifactBuild(error) => {
                self.artifact_failed(FuzzCliError::Artifact(error));
            }
            CampaignFailure::ArtifactStore {
                path,
                error,
                artifact,
            } => self.artifact_failed(store_refusal(&path, error, artifact)),
            CampaignFailure::CounterexampleStore {
                error,
                counterexample,
            } => self.artifact_failed(FuzzCliError::CounterexampleStore {
                source: error,
                counterexample,
            }),
        }
    }
}

fn batch_label(first: u64, batch: u64, findings: u64) -> String {
    let last = first + (batch - 1);
    if findings == 0 {
        format!("cases {first}..={last}")
    } else {
        format!("cases {first}..={last}, {findings} findings")
    }
}

pub(super) fn run_campaign(
    args: &FuzzCampaignArgs,
    target: FuzzTarget,
    render: RenderFlags,
) -> Result<CommandExitCode, FuzzCliError> {
    let planned = plan_campaign(args, target)?;
    let caps = RenderFlags {
        no_progress: render.no_progress || !args.progress,
        ..render
    }
    .caps();
    let bar = ProgressBar::start(caps, &FUZZ_CAMPAIGN_TASK, campaign_label(target));
    let sink = bar.sink();
    let mut host = CliHost::new(&*sink, planned.timeout, caps.mode == RenderMode::Ansi);
    let driven = run_plan(&planned.plan, &mut host);
    // Bar down first: the render thread owns stderr while it runs, and
    // its next frame moves the cursor up over the lines below. A
    // deadline or a failed batch leaves the bar short of its denominator.
    if driven
        .as_ref()
        .is_ok_and(|run| run.offset >= planned.plan.limit())
    {
        bar.finish();
    } else {
        bar.abort();
    }
    for line in &host.diagnostics {
        eprintln!("{line}");
    }
    let run = driven?;
    let outcome = run.outcome();
    write_stdout(&render_campaign_summary(target, &run.summary, outcome))?;
    // The error-backed outcomes carry their diagnostic through the typed
    // error, whose exit code is the outcome's.
    if let Some(error) = host.artifact_failure {
        return Err(error);
    }
    if let Some(source) = run.harness_failure {
        return Err(FuzzCliError::Harness(source));
    }
    if outcome == CampaignOutcome::NoEligibleCases {
        return Err(FuzzCliError::NoEligibleCases {
            cases: run.summary.cases,
            decoded: run.summary.decoded,
            unsupported: run.summary.unsupported,
            undefined: run.summary.undefined,
        });
    }
    Ok(outcome.exit_code())
}

/// Runs `work` on one scoped thread per job and returns the results in
/// order.
///
/// # Errors
///
/// [`WorkerFailure`] when a thread could not start or a job panicked.
pub(super) fn run_workers<T: Send, F: FnOnce() -> T + Send>(
    work: Vec<F>,
) -> Result<Vec<T>, WorkerFailure> {
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(work.len());
        let mut spawn_error = None;
        for job in work {
            match std::thread::Builder::new().spawn_scoped(scope, job) {
                Ok(handle) => handles.push(handle),
                Err(source) => {
                    spawn_error = Some(source);
                    break;
                }
            }
        }
        let mut runs = Vec::with_capacity(handles.len());
        let mut worker_panicked = false;
        for handle in handles {
            match handle.join() {
                Ok(run) => runs.push(run),
                Err(_) => worker_panicked = true,
            }
        }
        if worker_panicked {
            Err(WorkerFailure::Panicked)
        } else if let Some(source) = spawn_error {
            Err(WorkerFailure::Spawn(source))
        } else {
            Ok(runs)
        }
    })
}
