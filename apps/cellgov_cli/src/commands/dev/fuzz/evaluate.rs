//! `cellgov dev fuzz evaluate`: repeated equal-budget trials and their
//! ranking against a stored baseline.

use std::path::PathBuf;
use std::time::Instant;

use clap::{Args, ValueEnum};

use cellgov_fuzz::evaluation::{
    comparable, compare, run_trial, EvaluationEnvironment, EvaluationPlan, EvaluationResults,
    TrialOutcome, TrialRecord, CRATE_VERSION,
};
use cellgov_fuzz::reduce::ReductionRequest;
use cellgov_fuzz::FuzzTarget;

use super::campaign::{check_finding_limit, run_workers};
use super::error::FuzzCliError;
use super::evaluation_file::{read_results, write_results};
use super::host::{reports_progress, worker_count, write_stdout};
use super::options::{FuzzReduction, FuzzReductionPolicy, FuzzStrategy};
use super::outcome::{
    comparison_exit_code, render_comparison, render_evaluation_progress, render_evaluation_summary,
    EvaluationOutcome,
};
use crate::cli::exit::CommandExitCode;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The outcomes `dev fuzz evaluate` has beyond the shared 0-5 contract.
pub(super) const EVALUATE_EXIT_CODES: &str = "Exit codes particular to this command:
  1   the shared failed-operation status when --output could not be
      written or --baseline could not be read
  12  a trial's engine failed inside the harness; the results were
      still written
  16  the candidate regressed a validity or coverage metric against
      --baseline
  141 stdout was closed by a downstream reader";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz evaluate",
    lines: &[
        "cellgov dev fuzz evaluate ppu-instruction --trials 30 --cases 1000 --output target/fuzz-evaluation/ppu-instruction.json",
        "cellgov dev fuzz evaluate spu-sequence --trials 30 --cases 200 --sequence-words 16 --output candidate.json --baseline baseline.json",
    ],
};

/// Settings for repeated equal-budget trials of one engine.
#[derive(Debug, Args)]
#[command(after_help = EVALUATE_EXIT_CODES)]
pub(crate) struct FuzzEvaluateArgs {
    /// Engine every trial runs.
    #[arg(value_enum)]
    pub engine: FuzzEvaluateEngine,
    /// Number of trials; each runs one consecutive seed from --first-seed.
    #[arg(long, default_value_t = 10)]
    pub trials: u32,
    /// Seed of the first trial.
    #[arg(long, default_value_t = 1)]
    pub first_seed: u64,
    /// Case indices every trial considers.
    #[arg(long, default_value_t = 100)]
    pub cases: u64,
    /// Number of words generated for each sequence case.
    #[arg(long)]
    pub sequence_words: Option<u32>,
    /// Generate typed instruction forms or raw decoder words.
    #[arg(long, value_enum, default_value_t = FuzzStrategy::Structured)]
    pub strategy: FuzzStrategy,
    /// Maximum detailed findings each trial retains.
    #[arg(long, default_value_t = cellgov_fuzz::DEFAULT_MAX_FINDINGS)]
    pub finding_limit: u32,
    /// Reduce each trial's retained findings and record the cost.
    #[arg(long, value_enum, default_value_t = FuzzReduction::None)]
    pub reduction: FuzzReduction,
    /// Candidate selection policy for reduction.
    #[arg(long, value_enum, default_value_t = FuzzReductionPolicy::Deterministic)]
    pub reduction_policy: FuzzReductionPolicy,
    /// Maximum candidate evaluations spent on each finding.
    #[arg(long, default_value_t = cellgov_fuzz::reduce::DEFAULT_REDUCTION_BUDGET)]
    pub reduction_budget: u64,
    /// Trials run at once; defaults to available parallelism.
    #[arg(long)]
    pub workers: Option<usize>,
    /// Report a line after each trial.
    #[arg(long)]
    pub progress: bool,
    /// Write the versioned JSON results here.
    #[arg(long, value_name = "PATH")]
    pub output: PathBuf,
    /// Stored evaluation to rank these results against.
    #[arg(long, value_name = "PATH")]
    pub baseline: Option<PathBuf>,
}

/// Engine under repeated-trial evaluation.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum FuzzEvaluateEngine {
    /// Generated PPU instructions.
    PpuInstruction,
    /// Generated PPU sequences.
    PpuSequence,
    /// Generated SPU instructions.
    SpuInstruction,
    /// Generated SPU sequences.
    SpuSequence,
}

impl From<FuzzEvaluateEngine> for FuzzTarget {
    fn from(engine: FuzzEvaluateEngine) -> Self {
        match engine {
            FuzzEvaluateEngine::PpuInstruction => Self::PpuInstruction,
            FuzzEvaluateEngine::PpuSequence => Self::PpuSequence,
            FuzzEvaluateEngine::SpuInstruction => Self::SpuInstruction,
            FuzzEvaluateEngine::SpuSequence => Self::SpuSequence,
        }
    }
}

impl ReadsGlobals for FuzzEvaluateArgs {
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

/// Runs the evaluation and writes its results.
/// The command validates the request and any baseline before it starts the trials.
///
/// Facts: `testing.campaign.algorithm_stages`.
pub(super) fn run(
    args: &FuzzEvaluateArgs,
    globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    let plan = plan(args)?;
    let workers = worker_count(args.workers)?;
    let workers_u32 =
        u32::try_from(workers).map_err(|_| FuzzCliError::Invalid("workers exceed u32"))?;
    let baseline = args
        .baseline
        .as_ref()
        .map(|path| -> Result<EvaluationResults, FuzzCliError> {
            let baseline = read_results(path)?;
            comparable(&baseline.plan, &plan)?;
            Ok(baseline)
        })
        .transpose()?;
    let trials = run_trials(&plan, workers, args.progress, globals.quiet)?;
    let environment = EvaluationEnvironment {
        crate_version: CRATE_VERSION.to_owned(),
        os: std::env::consts::OS.to_owned(),
        arch: std::env::consts::ARCH.to_owned(),
        workers: workers_u32,
    };
    let harness_failure = trials.iter().find_map(|trial| match &trial.outcome {
        TrialOutcome::HarnessFailure { message } => Some((trial.seed, message.clone())),
        _ => None,
    });
    let results = EvaluationResults::from_trials(plan, environment, trials)?;
    write_results(&args.output, &results)?;
    write_stdout(&render_evaluation_summary(&EvaluationOutcome {
        target: results.plan.target,
        output: args.output.clone(),
        summary: results.summary.clone(),
    }))?;
    if let Some((seed, message)) = harness_failure {
        return Err(FuzzCliError::TrialHarness { seed, message });
    }
    match baseline {
        Some(baseline) => {
            let comparison = compare(&baseline, &results)?;
            write_stdout(&render_comparison(&comparison))?;
            Ok(comparison_exit_code(comparison.verdict()))
        }
        None => Ok(CommandExitCode::SUCCESS),
    }
}

fn plan(args: &FuzzEvaluateArgs) -> Result<EvaluationPlan, FuzzCliError> {
    let target = FuzzTarget::from(args.engine);
    if !target.generates_sequences() && args.sequence_words.is_some() {
        return Err(FuzzCliError::Invalid(
            "sequence-words applies only to sequence engines",
        ));
    }
    check_finding_limit(args.finding_limit)?;
    let reduction = match args.reduction {
        FuzzReduction::None => None,
        FuzzReduction::OnFinding => Some(ReductionRequest {
            policy: args.reduction_policy.into(),
            budget: args.reduction_budget,
        }),
    };
    if reduction.is_some_and(|request| request.budget == 0) {
        return Err(FuzzCliError::Invalid("reduction-budget must be positive"));
    }
    if args.output.to_str().is_none() {
        return Err(FuzzCliError::Invalid("output must be valid UTF-8"));
    }
    let plan = EvaluationPlan {
        sequence_words: args
            .sequence_words
            .unwrap_or(cellgov_fuzz::DEFAULT_SEQUENCE_WORDS),
        max_findings: args.finding_limit,
        reduction,
        ..EvaluationPlan::new(
            target,
            args.strategy.into(),
            args.cases,
            args.first_seed,
            args.trials,
        )
    };
    plan.validate()?;
    Ok(plan)
}

/// Runs every planned trial, `workers` at a time, and times each one.
fn run_trials(
    plan: &EvaluationPlan,
    workers: usize,
    progress: bool,
    quiet: bool,
) -> Result<Vec<TrialRecord>, FuzzCliError> {
    let mut trials = Vec::with_capacity(plan.seeds.len());
    for batch in plan.seeds.chunks(workers.max(1)) {
        let work = batch
            .iter()
            .map(|&seed| {
                move || {
                    let start = Instant::now();
                    let trial = run_trial(plan, seed);
                    let wall_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
                    trial.map(|mut trial| {
                        trial.wall_ms = Some(wall_ms);
                        trial
                    })
                }
            })
            .collect::<Vec<_>>();
        for trial in run_workers(work)? {
            let trial = trial?;
            if reports_progress(progress, quiet) {
                eprintln!(
                    "{}",
                    render_evaluation_progress(
                        trial.seed,
                        trials.len() as u64 + 1,
                        plan.seeds.len() as u64
                    )
                );
            }
            trials.push(trial);
        }
    }
    Ok(trials)
}
