//! `boot bench`: its flags, the run set of one title, and the report of a failed gate.

use std::path::{Path, PathBuf};

use cellgov_terminal::caps::RenderFlags;
use cellgov_terminal::progress::ProgressBar;

use crate::game;
use crate::progress::BENCH_PAIR_TASK;
use cellgov_boot::compose::ResolvedPlan;

use crate::cli::args::CliArgError;
use crate::cli::boot_cmd::{firmware_module_dir, resolve_boot_inputs, BootInputs};
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{value, Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::title::resolve_ps3_vfs_root;
use crate::commands::boot::args::TITLE_SELECTOR_GROUP;
use crate::commands::boot::measure::{
    bench_options, resolve_max_steps, selection_args, BenchArgs, RunRole,
};
use crate::commands::boot::BootSelection;

/// Each `boot bench --runs` sample costs a whole boot.
const MAX_BENCH_RUNS: usize = 25;

fn bench_runs(s: &str) -> Result<usize, CliArgError> {
    value::bounded_count(s, "runs", MAX_BENCH_RUNS)
}

/// The outcomes `boot bench` has beyond the shared 0-5 contract, and
/// how a sweep folds its cells' outcomes into one status.
const EXIT_CODES: &str = "Exit codes particular to this command:
  15  --strict-perf is set and the run set reaches no throughput
      verdict

With --all, every declared cell of every registry title runs in turn,
one summary line each, and the status is the worst cell's: 3 when a
set broke determinism, 5 when a cell moved off its anchor, 4 when a
cell's boot failed, 15 as above, 1 when a declared cell has no anchor
or no cell ran at all. A cell the registry declares pending, or whose
firmware or dump is not installed, is reported by name and gates
nothing.";

pub(crate) const EXAMPLES: Examples = Examples {
    path: "boot bench",
    lines: &[
        "cellgov boot bench --title flow --fw 4.93",
        "cellgov boot bench --title wipeout --fw 4.93 --runs 5 --no-anchor-check",
        "cellgov boot bench --all --runs 1",
    ],
};

/// `cellgov boot bench` -- the run set, which alone gates on the
/// anchor.
#[derive(Debug, Clone, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct BenchGateArgs {
    #[command(flatten)]
    pub bench: BenchArgs,
    // Each arg below names its own heading; see `BOOT_OVERRIDE_HEADING`.
    /// Gate every declared cell of every registry title, one after
    /// another; `--fw` / `--game-ver` narrow the cells.
    #[arg(long, group = TITLE_SELECTOR_GROUP, help_heading = None::<&'static str>)]
    pub all: bool,
    /// Drop the anchor gate for a measurement-only run.
    #[arg(long, help_heading = None::<&'static str>)]
    pub no_anchor_check: bool,
    /// Subprocess measurements to take. With `1` the determinism gate
    /// compares nothing, and the set reports that.
    #[arg(long, value_name = "N", default_value_t = crate::game::BENCH_DEFAULT_RUNS, value_parser = bench_runs, help_heading = None::<&'static str>)]
    pub runs: usize,
    /// Fail when the runs reach no throughput verdict. Use it only on
    /// a host that runs nothing else; elsewhere the spread measures
    /// the host.
    #[arg(long, help_heading = None::<&'static str>)]
    pub strict_perf: bool,
    /// With `--all`, write the sweep's tally here as tab-separated
    /// rows: a `cells`, `verdict` header, then one count per verdict.
    // The required selector group and these conflicts limit the tally to `--all`.
    #[arg(long, value_name = "PATH", conflicts_with_all = ["title", "content_id", "title_manifest"], help_heading = None::<&'static str>)]
    pub save_tally: Option<PathBuf>,
}

impl ReadsGlobals for BenchGateArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::Yes,
            format: Reads::No,
            quiet: Reads::Yes,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

/// Exit code: the runs of a set disagreed on step count, outcome or a
/// witness.
const EXIT_DETERMINISM_BREAK: i32 = exit_codes::DISAGREED;

/// Exit code: `--strict-perf` is set and the run set reaches no
/// throughput verdict.
pub(super) const EXIT_SPREAD_EXCEEDED: i32 = exit_codes::command_specific(15);

/// Exit code: a bench subprocess failed or its `BENCH_RESULT` line was
/// unparseable.
const EXIT_SUBPROCESS_FAIL: i32 = exit_codes::DIVERGED;

/// Exit code: the run disagreed with the title's committed anchor.
const EXIT_ANCHOR_DRIFT: i32 = exit_codes::ANCHOR_MOVED;

pub(super) fn separate_spawn_command_error(
    error: game::SpawnError,
) -> Result<game::SpawnError, CommandError> {
    match error {
        game::SpawnError::Command(error) => Err(error),
        error => Ok(error),
    }
}

/// Both `bench` and `bench-once` flatten [`BenchArgs`], so clap accepts
/// `--save-state-trace`, `--save-load-profile` and `--run-index` on
/// either. The run set forwards none of them to its children.
fn refuse_bench_once_only_flags(args: &BenchArgs) -> Result<(), CommandError> {
    if let Some(path) = &args.save_load_profile {
        return Err(CommandError::status(
            exit_codes::USAGE,
            format!(
                "boot bench: --save-load-profile {path} names one path, and a run set takes \
             several measurements that would each write over it. Take the profile with \
             `boot bench-once --save-load-profile PATH`."
            ),
        ));
    }
    if let Some(path) = &args.save_state_trace {
        return Err(CommandError::status(
            exit_codes::USAGE,
            format!(
                "boot bench: --save-state-trace {path} names one path, and a run set takes \
             several measurements that would each write over it. A traced boot is a \
             divergence diagnostic rather than a measurement, so take it with \
             `boot bench-once --save-state-trace PATH`."
            ),
        ));
    }
    if let Some(index) = args.run_index {
        return Err(CommandError::status(
            exit_codes::USAGE,
            format!(
                "boot bench: --run-index {index} has no meaning for a run set: the set stamps \
             each child it spawns with that child's own index. Pass it to \
             `boot bench-once` only."
            ),
        ));
    }
    Ok(())
}

/// A spread measurement needs at least two runs.
fn refuse_strict_perf_without_a_spread(gate_args: &BenchGateArgs) -> Result<(), CommandError> {
    if gate_args.strict_perf && gate_args.runs < 2 {
        return Err(CommandError::status(
            exit_codes::USAGE,
            "boot bench: --strict-perf enforces the cross-run spread, and --runs 1 \
             measures no spread to enforce. Take at least two runs, or drop \
             --strict-perf.",
        ));
    }
    Ok(())
}

pub(crate) fn run(
    gate_args: &BenchGateArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let (vfs_flag, render) = (globals.vfs_root.as_deref(), globals.render());
    let args: &BenchArgs = &gate_args.bench;
    // Validate the invocation before any store access.
    refuse_bench_once_only_flags(args)?;
    refuse_strict_perf_without_a_spread(gate_args)?;
    if gate_args.all {
        return super::sweep::run(gate_args, vfs_flag, render);
    }
    let vfs_root = resolve_ps3_vfs_root(vfs_flag)?;
    let inputs = resolve_boot_inputs(
        &args.selector,
        &args.selection,
        args.overrides.overrides(),
        &vfs_root,
        None,
        "boot bench",
    )?;
    let plan = ResolvedPlan::resolve(&inputs.title, &inputs.composition);
    let outcome = match run_bench_set(gate_args, &inputs, &plan, &args.selection, vfs_flag, render)?
    {
        Ok(o) => o,
        Err(error) => return report_spawn_failure(error),
    };
    Ok(gate_failure_exit(&outcome, &plan, &inputs)?.unwrap_or(CommandExitCode::SUCCESS))
}

/// Measure `inputs` as one run set under a progress bar.
///
/// The progress bar closes before return, so the caller can print to stderr.
///
/// # Errors
///
/// The set does not start if any of these inputs fail to resolve:
///
/// - the step cap
/// - the firmware module directory
/// - the forwarded selection
pub(super) fn run_bench_set(
    gate_args: &BenchGateArgs,
    inputs: &BootInputs,
    plan: &ResolvedPlan,
    selection: &BootSelection,
    vfs_flag: Option<&Path>,
    render: RenderFlags,
) -> Result<Result<game::BenchRunsOutcome, game::SpawnError>, CommandError> {
    let args = &gate_args.bench;
    let max_steps = resolve_max_steps(args, plan, inputs)?;
    let firmware_dir = firmware_module_dir(&inputs.composition)?;
    let owned = selection_args(selection, vfs_flag)?;
    Ok(ProgressBar::run(
        render.caps(),
        &BENCH_PAIR_TASK,
        inputs.title.name(),
        |sink| {
            game::bench_boot_runs(
                bench_options(
                    args,
                    inputs,
                    plan,
                    max_steps,
                    firmware_dir.as_deref(),
                    owned.as_args(),
                    RunRole {
                        check_anchor: !gate_args.no_anchor_check,
                        // The set overwrites this with each child's own index.
                        run_index: 0,
                    },
                ),
                game::ThroughputPolicy {
                    runs: gate_args.runs,
                    strict: gate_args.strict_perf,
                },
                sink,
            )
        },
    ))
}

fn report_spawn_failure(error: game::SpawnError) -> Result<CommandExitCode, CommandError> {
    let e = separate_spawn_command_error(error)?;
    eprintln!("boot bench: {e}");
    let captured_stdout = e.captured_stdout();
    if !captured_stdout.is_empty() {
        eprintln!("stdout:\n{captured_stdout}");
    }
    let captured_stderr = e.captured_stderr();
    if !captured_stderr.is_empty() {
        eprintln!("stderr:\n{captured_stderr}");
    }
    Ok(CommandExitCode::new(EXIT_SUBPROCESS_FAIL))
}

/// Writes a gate failure to stderr and returns its exit code.
/// Returns `None` when the gate passes.
fn gate_failure_exit(
    outcome: &game::BenchRunsOutcome,
    plan: &ResolvedPlan,
    inputs: &BootInputs,
) -> Result<Option<CommandExitCode>, CommandError> {
    let code = match outcome.gate {
        game::BenchGate::Pass => return Ok(None),
        game::BenchGate::DeterminismBreak => report_determinism_break(outcome),
        game::BenchGate::AnchorDrift => report_anchor_drift(outcome, plan, inputs)?,
        game::BenchGate::SpreadExceeded => report_spread_exceeded(outcome)?,
    };
    Ok(Some(CommandExitCode::new(code)))
}

fn report_determinism_break(outcome: &game::BenchRunsOutcome) -> i32 {
    // A single run can move two witnesses, so a set of N runs can report
    // more than N disagreements.
    eprintln!(
        "boot bench: {} disagreement(s) across the {} run(s) of the set:",
        outcome.determinism_failures.len(),
        outcome.runs.len(),
    );
    for failure in &outcome.determinism_failures {
        eprintln!("  {failure}");
    }
    eprintln!(
        "the runs took identical inputs, so a disagreement is a determinism \
         defect. The report on stdout gives one of three things: the first step \
         two traced re-runs diverge at, the commands that find it, or the reason \
         the localization could not run. \
         exiting with status {EXIT_DETERMINISM_BREAK}"
    );
    EXIT_DETERMINISM_BREAK
}

fn report_anchor_drift(
    outcome: &game::BenchRunsOutcome,
    plan: &ResolvedPlan,
    inputs: &BootInputs,
) -> Result<i32, CommandError> {
    let game::AnchorVerdict::Drift(failures) = &outcome.anchor else {
        return Err(CommandError::failed(
            "boot bench: anchor-drift gate carried no drift verdict",
        ));
    };
    let cell = plan
        .cell
        .as_ref()
        .map_or_else(String::new, |c| format!(" {}", c.label()));
    eprintln!(
        "boot bench: {} disagreement(s) with the committed anchor for {} \
         (content id {}{cell}):",
        failures.len(),
        inputs.title.name(),
        inputs.title.content_id,
    );
    for failure in failures {
        eprintln!("  {failure}");
    }
    eprintln!(
        "this run used the configuration the cell's anchor was recorded under, so \
         the movement is a regression until it is attributed to a change. \
         Once it is, re-bless with:\n  \
         cargo run --release -p cellgov_cli -- dev record-anchors --title {}\n\
         --no-anchor-check drops this gate for a measurement-only run.\n\
         exiting with status {EXIT_ANCHOR_DRIFT}",
        inputs.title.name(),
    );
    Ok(EXIT_ANCHOR_DRIFT)
}

fn report_spread_exceeded(outcome: &game::BenchRunsOutcome) -> Result<i32, CommandError> {
    let detail = match outcome.throughput {
        game::ThroughputVerdict::Inconclusive { spread_pct, .. } => format!(
            "the {} runs spread {spread_pct:.2}%, above the \
             {:.1}% ceiling",
            outcome.runs.len(),
            game::BENCH_SPREAD_CEILING_PCT,
        ),
        game::ThroughputVerdict::Unmeasurable => {
            "a run reported a zero wall, so there is no spread to compare".to_string()
        }
        game::ThroughputVerdict::Measured { .. } => {
            return Err(CommandError::failed(
                "boot bench: spread-exceeded gate carried a measured verdict",
            ))
        }
    };
    eprintln!(
        "boot bench: --strict-perf: no throughput verdict -- {detail}. \
         Without --strict-perf this reports and exits 0: elapsed time on a host \
         running anything else measures the host. \
         exiting with status {EXIT_SPREAD_EXCEEDED}"
    );
    Ok(EXIT_SPREAD_EXCEEDED)
}

#[cfg(test)]
#[path = "tests/spawn_error_tests.rs"]
mod spawn_error_tests;
