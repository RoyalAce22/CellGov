//! `dev record-anchors` rewrites committed anchors for declared cells.
//! The witness suite reads the resulting `boot_summary.json` for each cell.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use cellgov_compare::bench::{
    anchor_from_measurement, load_anchor, parse_bench_result, AnchorLoadError, AnchorMeasurement,
    ParseBenchError,
};
use cellgov_compare::boot_history::{self, BootHistoryEntry};
use cellgov_compare::runner_cellgov::BootOutcome;
use cellgov_compare::witness_parse::parse_witness_lines;
use cellgov_compare::witness_parse::UnsupportedSyscallWitness;
use cellgov_compare::witnesses::{BOOT_STARTED_SENTINEL, TITLE_NOT_INSTALLED_SENTINEL};
use cellgov_compare::{BootSummary, CheckpointKind, RunIdentity, RUN_IDENTITY_SENTINEL};
use cellgov_terminal::progress::{ProgressBar, ProgressSink as _};
use cellgov_time::Budget;

use crate::cli::declared_cells::{
    declared_cells, filter_declared, read_registry, refuse_undeclared, select_titles,
    split_pending, DeclaredCell,
};
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::title::DEFAULT_TITLE_REGISTRY_DIR;
use cellgov_boot::manifest::{CellDisagreement, CellKey};

use crate::paths::{boot_anchor_path, history_path, workspace_root};
use crate::progress::RECORD_ANCHORS_TASK;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev record-anchors",
    lines: &[
        "cellgov dev record-anchors --title flow",
        "cellgov dev record-anchors --all --fw 4.93",
    ],
};

/// Which titles `cellgov dev record-anchors` re-measures.
#[derive(Debug, clap::Args)]
#[group(required = true, multiple = false)]
pub(crate) struct AnchorScope {
    /// Re-measure every title in the registry.
    #[arg(long)]
    pub all: bool,
    /// Re-measure one title by short name.
    #[arg(long, value_name = "NAME")]
    pub title: Option<String>,
}

/// `cellgov dev record-anchors`
#[derive(Debug, clap::Args)]
pub(crate) struct RecordAnchorsArgs {
    #[command(flatten)]
    pub scope: AnchorScope,
    /// Record only the declared cells at this firmware version.
    #[arg(long, value_name = "VERSION")]
    pub fw: Option<String>,
    /// Record only the declared cells at this game version.
    #[arg(long, value_name = "base|VERSION")]
    pub game_ver: Option<String>,
    /// Registry directory; must be the one the measurement reads.
    #[arg(long, value_name = "DIR")]
    pub registry: Option<PathBuf>,
}

impl ReadsGlobals for RecordAnchorsArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::No,
            format: Reads::No,
            quiet: Reads::Yes,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

pub(super) fn run(
    args: &RecordAnchorsArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let default_registry = workspace_root().join(DEFAULT_TITLE_REGISTRY_DIR);
    let registry = match &args.registry {
        Some(given) => {
            reject_unforwardable_registry(given, &default_registry)?;
            given.clone()
        }
        None => default_registry,
    };

    let titles = read_registry(&registry)?;
    if titles.is_empty() {
        return Err(CommandError::failed(format!(
            "no title manifests under {}",
            registry.display()
        )));
    }

    let one = args.scope.title.as_deref();
    let selected = select_titles(&titles, one)?;
    refuse_undeclared(&selected)?;
    let jobs = filter_declared(
        selected.into_iter().flat_map(declared_cells).collect(),
        args.fw.as_deref(),
        args.game_ver.as_deref(),
        "record-anchors",
    )?;
    // An explicit `--fw` or `--game-ver` lets the command measure a pending cell.
    let narrowed = args.fw.is_some() || args.game_ver.is_some();
    let (jobs, pending) = split_pending(jobs, narrowed);
    for job in &pending {
        println!(
            "{}: skipped -- declared pending ({})",
            job.label(),
            job.pending.as_deref().unwrap_or_default()
        );
    }
    if jobs.is_empty() {
        return Err(CommandError::failed(format!(
            "every selected cell is declared pending ({}); nothing to record. Name one with \
             --fw / --game-ver to measure it regardless",
            pending
                .iter()
                .map(Job::label)
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }

    let strict = one.is_some();
    let mut recorded = 0usize;
    let total = jobs.len();
    let bar = ProgressBar::start(globals.render().caps(), &RECORD_ANCHORS_TASK, "cells");
    let sink = bar.sink();
    sink.totals(0, total as u64);
    for (index, job) in jobs.iter().enumerate() {
        sink.item_started(&format!("{} ({}/{total})", job.label(), index + 1));
        if record_one(job, strict)? {
            recorded += 1;
        }
        sink.advanced(1);
    }
    sink.finished();
    bar.finish();
    if recorded == 0 {
        return Err(CommandError::failed(format!(
            "none of the {total} declared cell(s) is installed; nothing recorded"
        )));
    }
    Ok(CommandExitCode::SUCCESS)
}

type Job = DeclaredCell;

struct Measurement {
    witnesses: BTreeMap<String, u64>,
    unsupported_syscalls: BTreeMap<u64, UnsupportedSyscallWitness>,
    steps: u64,
    budget: Budget,
    outcome: BootOutcome,
    identity: RunIdentity,
}

impl Measurement {
    fn into_anchor(self, checkpoint: CheckpointKind) -> AnchorMeasurement {
        AnchorMeasurement {
            checkpoint,
            outcome: self.outcome,
            steps: self.steps,
            budget: self.budget,
            witnesses: self.witnesses,
            unsupported_syscalls: self.unsupported_syscalls,
            identity: self.identity,
        }
    }
}

/// Uses the child's reported identity to validate the destination cell.
/// The child can ignore a selection flag.
fn cell_disagreements(identity: &RunIdentity, cell: &CellKey) -> Vec<String> {
    cell.disagreements(identity)
        .into_iter()
        .map(|d| match d {
            CellDisagreement::Overridden { names } => format!(
                "applied boot override(s) {}, which no anchor is recorded under",
                names.join(" ")
            ),
            CellDisagreement::FirmwareMismatch { cell, recorded } => {
                format!("composed firmware {recorded} rather than {cell}")
            }
            CellDisagreement::NoFirmware { cell } => {
                format!("composed no managed firmware rather than firmware {cell}")
            }
            CellDisagreement::GameVersionMismatch { cell, recorded } => format!(
                "composed game version {recorded} rather than {}",
                cell.as_deref().unwrap_or("(none)")
            ),
            CellDisagreement::NoGameVersion { cell } => {
                format!("composed game version (none) rather than {cell}")
            }
        })
        .collect()
}

/// Boots one cell, or returns `None` when its dump is not installed.
///
/// # Errors
///
/// Returns an error for every failure except the title-not-installed marker.
fn measure(job: &Job) -> Result<Option<Measurement>, CommandError> {
    let exe = std::env::current_exe()
        .map_err(|error| CommandError::failed(format!("current_exe: {error}")))?;
    let output = bench_once_command(exe, job)
        .current_dir(workspace_root())
        .output()
        .map_err(|error| CommandError::failed(format!("spawn boot bench-once: {error}")))?;
    crate::cli::exit::propagate_interrupt(output.status)?;

    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
        if stderr.contains(TITLE_NOT_INSTALLED_SENTINEL) {
            return Ok(None);
        }
        let phase = if stderr.contains(BOOT_STARTED_SENTINEL) {
            "boot started then failed"
        } else {
            "boot inputs failed to resolve (dump present but unusable?)"
        };
        return Err(CommandError::failed(format!(
            "{}: {phase}; refusing to record a broken run. stderr tail:\n{}",
            job.label(),
            stderr.lines().rev().take(8).collect::<Vec<_>>().join("\n")
        )));
    }
    parse_measurement(job, &stdout, &stderr).map(Some)
}

fn bench_once_command(exe: PathBuf, job: &Job) -> Command {
    let mut cmd = Command::new(exe);
    cmd.arg("boot")
        .arg("bench-once")
        // Both streams go to pipes, so suppress terminal progress output.
        .arg("--no-progress")
        .arg("--title")
        .arg(&job.short_name)
        .arg("--fw")
        .arg(&job.cell.fw)
        .arg("--max-steps")
        .arg(job.max_steps.to_string())
        .arg("--checkpoint")
        .arg(job.checkpoint.as_cli_str());
    // The boot resolver refuses `--game-ver` for a firmware-shipped title.
    if let Some(v) = &job.cell.game_ver {
        cmd.arg("--game-ver").arg(v);
    }
    cmd
}

/// The measurement in a successful child's output, or an error when the
/// output does not parse or names another cell.
fn parse_measurement(job: &Job, stdout: &str, stderr: &str) -> Result<Measurement, CommandError> {
    let witnesses = parse_witness_lines(stderr).map_err(|errors| {
        let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
        CommandError::failed(format!(
            "{}: malformed witness lines:\n  {}",
            job.label(),
            lines.join("\n  ")
        ))
    })?;

    let parsed = parse_bench_result(stdout).map_err(|error| match error {
        ParseBenchError::DuplicateResultLine => CommandError::failed(format!(
            "{}: more than one BENCH_RESULT line; refusing to record from output that \
             cannot be attributed to one run",
            job.label()
        )),
        other => CommandError::failed(format!("{}: {other}", job.label())),
    })?;
    for warning in &parsed.warnings {
        eprintln!("{}: warning: {warning}", job.label());
    }
    let result = parsed.result;
    // The boot writes an identity line even when its payload is empty.
    let identity = RunIdentity::parse_sentinel_lines(stderr)
        .map_err(|error| CommandError::failed(format!("{}: {error}", job.label())))?
        .ok_or_else(|| {
            CommandError::failed(format!(
                "{}: the boot printed no {RUN_IDENTITY_SENTINEL} line; refusing to record an \
                 anchor that cannot name what it was measured against",
                job.label()
            ))
        })?;
    let disagreements = cell_disagreements(&identity, &job.cell);
    if !disagreements.is_empty() {
        return Err(CommandError::failed(format!(
            "{}: the run {}; refusing to file the measurement under that cell. The \
             anchor tree is keyed by the composed identity triple and records no boot \
             override, so the gate would hold one configuration against another \
             configuration's run",
            job.label(),
            disagreements.join(", and ")
        )));
    }
    Ok(Measurement {
        witnesses: witnesses.values,
        unsupported_syscalls: witnesses.unsupported_syscalls,
        steps: result.steps as u64,
        budget: result.budget,
        outcome: result.outcome,
        identity,
    })
}

/// Reads the history. An absent file counts as empty.
fn read_history(path: &Path) -> Result<String, CommandError> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(CommandError::failed(format!(
            "read {}: {e}; refusing to treat an unreadable history as empty",
            path.display(),
            e = error,
        ))),
    }
}

/// Reads the committed anchor or returns `None` for an absent file.
fn read_previous_anchor(job: &Job, path: &Path) -> Result<Option<BootSummary>, CommandError> {
    load_anchor(path).map_err(|error| match error {
        AnchorLoadError::Read { .. } => CommandError::failed(format!(
            "{}: {error}; refusing to treat an unreadable anchor as absent",
            job.label(),
        )),
        AnchorLoadError::Parse { .. } => CommandError::failed(format!(
            "{}: {error}; the anchor exists but is malformed. Repair it rather than \
             letting this run recreate it without its recorded witness classes.",
            job.label(),
        )),
    })
}

/// Rewrites one cell's anchor and preserves its promoted witness classes.
///
/// With `--all`, an uninstalled title returns `Ok(false)`. A named title returns an error.
fn record_one(job: &Job, strict: bool) -> Result<bool, CommandError> {
    let Some(measured) = measure(job)? else {
        if strict {
            return Err(CommandError::failed(format!(
                "{}: the title's dump is not installed",
                job.label()
            )));
        }
        println!("{}: skipped -- not installed on this machine", job.label());
        return Ok(false);
    };

    let root = workspace_root();
    let path = boot_anchor_path(&root, &job.content_id, &job.cell);
    let previous = read_previous_anchor(job, &path)?;

    // Parse history first. If it is malformed, an error leaves the anchor untouched.
    let hist_path = history_path(&root, &job.content_id, &job.cell);
    let existing_history = read_history(&hist_path)?;
    let history_entries = boot_history::parse(&existing_history)
        .map_err(|error| CommandError::failed(format!("parse {}: {error}", hist_path.display())))?;
    // Use the `Display` form that `BootOutcome::from_str` reads.
    let outcome = measured.outcome.to_string();
    let steps = measured.steps;
    let history_entry = BootHistoryEntry::new_if_changed(
        history_entries.last(),
        steps,
        &outcome,
        measured.witnesses.clone(),
        measured.identity.clone(),
    );

    let summary = anchor_from_measurement(
        previous.as_ref(),
        measured.into_anchor(job.checkpoint.kind()),
    )
    .map_err(|error| {
        CommandError::failed(format!(
            "{}: recorded summary is invalid: {error}",
            job.label()
        ))
    })?;

    write_anchor(&path, &summary)?;
    report_identity_move(
        job,
        previous.as_ref().map(|p| &p.identity),
        &summary.identity,
    );

    match history_entry {
        None => println!(
            "{}: unchanged ({outcome}, {steps} steps, {} witnesses)",
            job.label(),
            summary.witnesses.len()
        ),
        Some(entry_line) => {
            append_history(&hist_path, existing_history, &entry_line)?;
            println!(
                "{}: moved ({outcome}, {steps} steps) -- {}",
                job.label(),
                entry_line.changed.join(", ")
            );
        }
    }
    Ok(true)
}

fn write_anchor(path: &Path, summary: &BootSummary) -> Result<(), CommandError> {
    let dir = path.parent().ok_or_else(|| {
        CommandError::failed(format!("{} has no parent directory", path.display()))
    })?;
    std::fs::create_dir_all(dir)
        .map_err(|error| CommandError::failed(format!("create {}: {error}", dir.display())))?;
    let json = serde_json::to_string_pretty(summary)
        .map_err(|error| CommandError::failed(format!("serialize {}: {error}", path.display())))?;
    std::fs::write(path, json + "\n")
        .map_err(|error| CommandError::failed(format!("write {}: {error}", path.display())))
}

fn report_identity_move(job: &Job, previous: Option<&RunIdentity>, current: &RunIdentity) {
    let Some(previous) = previous.filter(|p| !p.is_empty() && *p != current) else {
        return;
    };
    println!(
        "{}: measured against a different identity triple than the previous anchor named",
        job.label()
    );
    for line in previous.render_lines() {
        println!("  was  {line}");
    }
    for line in current.render_lines() {
        println!("  now  {line}");
    }
}

fn append_history(
    path: &Path,
    existing: String,
    entry: &BootHistoryEntry,
) -> Result<(), CommandError> {
    let line = boot_history::render_line(entry)
        .map_err(|error| CommandError::failed(format!("serialize history entry: {error}")))?;
    let mut text = existing;
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&line);
    std::fs::write(path, text)
        .map_err(|error| CommandError::failed(format!("write {}: {error}", path.display())))
}

/// Checks the requested registry for anchor measurement.
///
/// # Errors
///
/// If the registry differs from the default, returns an error.
/// `boot bench-once --title` uses the registry of the workspace root.
fn reject_unforwardable_registry(registry: &Path, default: &Path) -> Result<(), CommandError> {
    let same = match (registry.canonicalize(), default.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => registry == default,
    };
    if !same {
        return Err(CommandError::failed(format!(
            "record-anchors: --registry {} is not the registry the measurement reads. \
             The boot is re-entered as `boot bench-once --title <name>`, which resolves \
             names against {}, so the anchor would be measured from one manifest and \
             filed under another. Point --registry at {} or drop it.",
            registry.display(),
            default.display(),
            default.display(),
        )));
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/record_anchors_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/record_anchors_override_tests.rs"]
mod override_tests;
