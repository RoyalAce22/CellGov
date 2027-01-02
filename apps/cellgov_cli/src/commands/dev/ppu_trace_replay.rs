//! `dev ppu-trace-replay`: replay the PPU instruction trace the patched
//! RPCS3 writes (`bridges/rpcs3-patch/0003-cellgov-ppu-trace.patch`) and
//! report each decoded kind and the class of each failing record.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write;
use std::path::PathBuf;

use cellgov_fuzz::ppu_trace::{
    console_vectors, differing_fields, replay_trace, PpuTraceClass, PpuTraceFailure,
    PpuTraceOptions, PpuTraceReport,
};
use cellgov_ppu::differential::rpcs3_capture::read_trace_bytes;
use cellgov_ppu::differential::ControlRegisters;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, OutputFormat, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The outcomes `dev ppu-trace-replay` has beyond the shared 0-5 contract.
const PPU_TRACE_REPLAY_EXIT_CODES: &str = "Failure classes:
  undefined          the documents leave every differing bit undefined
  cellgov-defect     a console vector with the record's inputs agrees with RPCS3
  rpcs3-divergence   a console vector with the record's inputs agrees with CellGov
  context-dependent  the outcome depends on state one replayed instruction lacks
  unclassified       no other class fits

Exit codes particular to this command:
  1   a failure is a cellgov-defect or unclassified; also the shared
      failed-operation status when TRACE or --references could not be
      read or parsed
  10  no failure needs triage and no record was replayed: the trace
      holds none, or --skip-context-dependent skipped every one
  141 stdout was closed by a downstream reader";

/// Exit code when the command replays zero records.
pub(crate) const EXIT_NOTHING_REPLAYED: i32 = exit_codes::command_specific(10);

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ppu-trace-replay",
    lines: &[
        "cellgov dev ppu-trace-replay target/ppu_trace.bin --references crates/cellgov_fuzz/tests/fixtures/ppu_reference",
        "cellgov dev ppu-trace-replay target/ppu_trace.bin --skip-context-dependent --format json",
    ],
};

/// `cellgov dev ppu-trace-replay`
#[derive(Debug, clap::Args)]
#[command(after_help = PPU_TRACE_REPLAY_EXIT_CODES)]
pub(crate) struct PpuTraceReplayArgs {
    /// The trace the patched RPCS3 wrote.
    #[arg(value_name = "TRACE")]
    pub trace: PathBuf,
    /// Directory of PPU reference files whose console vectors decide a
    /// failure.
    #[arg(long, value_name = "DIR")]
    pub references: Option<PathBuf>,
    /// Count the reservation and time-base records as skipped.
    #[arg(long)]
    pub skip_context_dependent: bool,
    /// Most failures to list; the counts cover every record.
    #[arg(long, value_name = "N", default_value_t = 20)]
    pub max_failures: usize,
}

impl ReadsGlobals for PpuTraceReplayArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::No,
            format: Reads::Yes,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

/// Replays the trace and prints the report.
///
/// # Errors
///
/// Returns an error when:
/// - the command cannot read or parse the trace,
/// - the command cannot read or parse the reference directory, or
/// - a write to stdout fails for a reason other than a closed pipe.
pub(super) fn run(
    args: &PpuTraceReplayArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    run_to(args, globals.format, &mut std::io::stdout())
}

/// Replays the trace and writes the report to `out`.
///
/// # Errors
///
/// The same errors as [`run`], with a write to `out` in place of stdout.
fn run_to(
    args: &PpuTraceReplayArgs,
    format: OutputFormat,
    out: &mut impl Write,
) -> Result<CommandExitCode, CommandError> {
    let report = replay(args)?;
    let text = match format {
        OutputFormat::Human => render_human(&report, args.max_failures),
        OutputFormat::Json => render_json(&report, args.max_failures),
    };
    match out.write_all(text.as_bytes()) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {
            return Ok(CommandExitCode::new(exit_codes::BROKEN_PIPE));
        }
        Err(error) => {
            return Err(CommandError::failed(format!(
                "ppu-trace-replay: stdout write: {error}"
            )));
        }
    }
    let replayed = report.kinds.iter().any(|row| row.passed + row.failed > 0);
    Ok(if report.triage_count() > 0 {
        CommandExitCode::new(exit_codes::FAILED)
    } else if !replayed {
        CommandExitCode::new(EXIT_NOTHING_REPLAYED)
    } else {
        CommandExitCode::SUCCESS
    })
}

fn replay(args: &PpuTraceReplayArgs) -> Result<PpuTraceReport, CommandError> {
    let bytes = std::fs::read(&args.trace).map_err(|error| {
        CommandError::failed(format!(
            "ppu-trace-replay: {}: {error}",
            args.trace.display()
        ))
    })?;
    let records = read_trace_bytes(&bytes).map_err(|error| {
        CommandError::failed(format!(
            "ppu-trace-replay: {}: {error}",
            args.trace.display()
        ))
    })?;
    let console = match &args.references {
        Some(dir) => console_vectors(dir)
            .map_err(|error| CommandError::failed(format!("ppu-trace-replay: {error}")))?,
        None => Vec::new(),
    };
    let options = PpuTraceOptions {
        skip_context_dependent: args.skip_context_dependent,
    };
    Ok(replay_trace(&records, &console, options))
}

/// What the trace says about VRSAVE, the FPSCR and the VSCR.
fn control_note(report: &PpuTraceReport) -> &'static str {
    match report.control_registers {
        Some(ControlRegisters::Recorded) => "vrsave, fpscr and vscr compared",
        Some(ControlRegisters::NotRecorded) => {
            "vrsave, fpscr and vscr not recorded by this trace version, so not compared"
        }
        None => "no record",
    }
}

fn control_token(report: &PpuTraceReport) -> &'static str {
    match report.control_registers {
        Some(ControlRegisters::Recorded) => "recorded",
        Some(ControlRegisters::NotRecorded) => "not_recorded",
        None => "none",
    }
}

fn class_detail(class: &PpuTraceClass) -> String {
    match class {
        PpuTraceClass::Undefined { sets } => {
            let ids: Vec<&str> = sets.iter().map(|set| set.id()).collect();
            ids.join(",")
        }
        PpuTraceClass::CellGovDefect { vector } | PpuTraceClass::Rpcs3Divergence { vector } => {
            vector.clone()
        }
        PpuTraceClass::ContextDependent | PpuTraceClass::Unclassified => String::new(),
    }
}

/// Failures counted by class name, in name order.
fn class_counts(report: &PpuTraceReport) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for failure in &report.failures {
        *counts.entry(failure.class.name()).or_default() += 1;
    }
    counts
}

/// Lists up to `max_failures` failures and counts the rest.
pub(crate) fn render_human(report: &PpuTraceReport, max_failures: usize) -> String {
    let mut text = String::new();
    let _ = writeln!(
        text,
        "ppu-trace-replay: {} record(s); {}",
        report.records,
        control_note(report)
    );
    for row in &report.kinds {
        let _ = writeln!(
            text,
            "kind {} seen={} passed={} failed={} skipped={}",
            row.kind, row.seen, row.passed, row.failed, row.skipped
        );
    }
    let _ = writeln!(
        text,
        "unreached {} kind(s): {}",
        report.unreached.len(),
        report.unreached.join(" ")
    );
    for failure in report.failures.iter().take(max_failures) {
        let _ = writeln!(text, "{}", failure_line(failure));
    }
    if report.failures.len() > max_failures {
        let _ = writeln!(
            text,
            "... {} more failure(s) not listed",
            report.failures.len() - max_failures
        );
    }
    let classes: Vec<String> = class_counts(report)
        .into_iter()
        .map(|(name, count)| format!("{name}={count}"))
        .collect();
    let triage = report.triage_count();
    let _ = writeln!(
        text,
        "summary: {} failure(s) [{}], {triage} to triage",
        report.failures.len(),
        classes.join(" ")
    );
    text
}

fn failure_line(failure: &PpuTraceFailure) -> String {
    let detail = class_detail(&failure.class);
    let detail = if detail.is_empty() {
        String::new()
    } else {
        format!(" ({detail})")
    };
    format!(
        "failure record={} pc=0x{:08x} raw=0x{:08x} kind={} class={}{detail} fields=[{}]",
        failure.record,
        failure.pc,
        failure.raw,
        failure.kind,
        failure.class.name(),
        differing_fields(&failure.outcome).join(",")
    )
}

/// The report as one JSON document, listing up to `max_failures`
/// failures.
pub(crate) fn render_json(report: &PpuTraceReport, max_failures: usize) -> String {
    let kinds: Vec<serde_json::Value> = report
        .kinds
        .iter()
        .map(|row| {
            serde_json::json!({
                "kind": row.kind,
                "seen": row.seen,
                "passed": row.passed,
                "failed": row.failed,
                "skipped": row.skipped,
            })
        })
        .collect();
    let failures: Vec<serde_json::Value> = report
        .failures
        .iter()
        .take(max_failures)
        .map(|failure| {
            serde_json::json!({
                "record": failure.record,
                "pc": failure.pc,
                "raw": failure.raw,
                "kind": failure.kind,
                "class": failure.class.name(),
                "detail": class_detail(&failure.class),
                "fields": differing_fields(&failure.outcome),
            })
        })
        .collect();
    let document = serde_json::json!({
        "records": report.records,
        "control_registers": control_token(report),
        "kinds": kinds,
        "unreached": report.unreached,
        "failure_count": report.failures.len(),
        "triage_count": report.triage_count(),
        "failure_classes": class_counts(report),
        "failures": failures,
    });
    format!("{document:#}\n")
}

#[cfg(test)]
#[path = "tests/ppu_trace_replay_tests.rs"]
mod tests;
