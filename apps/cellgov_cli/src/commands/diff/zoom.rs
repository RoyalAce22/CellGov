//! `cellgov diff zoom`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{value, Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::self_load::load_file;

use super::exit_status::EXIT_CORRUPT_TRACE;

/// Exit code: one or both windows lack the step `diff zoom` was asked for.
const EXIT_MISSING_STEP: i32 = exit_codes::command_specific(30);

/// The outcomes `diff zoom` has beyond the shared 0-5 contract.
const EXIT_CODES: &str = "Exit codes particular to this command:
  30  one or both windows lack the requested step
  31  a zoom trace failed to decode";

pub(super) const EXAMPLES: Examples = Examples {
    path: "diff zoom",
    lines: &["cellgov diff zoom cellgov.zoom.state rpcs3.zoom.state 0x1f4"],
};

/// `cellgov diff zoom`
#[derive(Debug, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct ZoomArgs {
    /// First zoom capture.
    #[arg(value_name = "A.zoom.state")]
    pub a: String,
    /// Second zoom capture.
    #[arg(value_name = "B.zoom.state")]
    pub b: String,
    /// Step to zoom into; `0x` for hex. With --unit, the SPU's own
    /// step.
    #[arg(value_name = "STEP", value_parser = value::step_count)]
    pub step: u64,
    /// Zoom into this SPU unit's snapshot instead of the PPU's.
    #[arg(long, value_name = "ID")]
    pub unit: Option<u64>,
}

impl ReadsGlobals for ZoomArgs {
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

/// Per-field register diff at the named step: the PPU's, or with `unit`
/// that SPU's.
///
/// # Exit status
///
/// - Status 0 means every fingerprint field and the PC agree.
/// - Status 1 means a register field or the PC differs.
/// - [`EXIT_MISSING_STEP`] means one or both windows omit the step.
/// - [`EXIT_CORRUPT_TRACE`] means a zoom trace failed to decode.
///
/// # Errors
///
/// Returns an error if the command cannot read a trace file.
pub(super) fn run(args: &ZoomArgs, _globals: &Globals) -> Result<CommandExitCode, CommandError> {
    use cellgov_compare::{zoom_lookup, ZoomLookup};
    let step = args.step;
    let a_bytes = load_file(&args.a)?;
    let b_bytes = load_file(&args.b)?;
    if let Some(unit) = args.unit {
        return Ok(spu_zoom(
            &a_bytes,
            &b_bytes,
            cellgov_event::UnitId::new(unit),
            step,
        ));
    }
    match zoom_lookup(&a_bytes, &b_bytes, step) {
        ZoomLookup::Found {
            step,
            a_pc,
            b_pc,
            diffs,
        } => {
            let rows: Vec<String> = diffs
                .iter()
                .map(|d| format!("{:<5}  a=0x{:016x}  b=0x{:016x}", d.field, d.a, d.b))
                .collect();
            Ok(print_zoom_found("", step, a_pc, b_pc, &rows))
        }
        ZoomLookup::MissingStep {
            step,
            a_missing,
            b_missing,
        } => Ok(print_missing_step("", step, a_missing, b_missing)),
        ZoomLookup::CorruptTrace { a_error, b_error } => Ok(print_corrupt_zoom(a_error, b_error)),
    }
}

/// Prints the zoom report for a step present in both windows.
///
/// Use an empty `label` for the PPU. For an SPU, use its unit label.
/// Format `rows` at the unit's register width. If the PCs differ, the report
/// shows the mismatch even when `rows` is empty.
fn print_zoom_found(
    label: &str,
    step: u64,
    a_pc: u64,
    b_pc: u64,
    rows: &[String],
) -> CommandExitCode {
    if !rows.is_empty() {
        println!(
            "ZOOM {label}step={step} a_pc=0x{a_pc:x} b_pc=0x{b_pc:x}  {} field(s) differ:",
            rows.len()
        );
        for row in rows {
            println!("  {row}");
        }
        return CommandExitCode::new(exit_codes::FAILED);
    }
    if a_pc != b_pc {
        println!(
            "PC_DIFF {label}step={step} a_pc=0x{a_pc:x} b_pc=0x{b_pc:x}  registers agree but control flow diverged; the PC split is the divergence"
        );
        return CommandExitCode::new(exit_codes::FAILED);
    }
    println!("NO_FIELD_DIFF {label}step={step} pc=0x{a_pc:x}  snapshots agree on every fingerprint field and PC; if the hash stream diverged at this step, the harness is skewing snapshots against hashes -- investigate, do not resume the scan");
    CommandExitCode::SUCCESS
}

/// The MISSING_STEP line; `prefix` names the SPU unit, or is empty for
/// the PPU.
fn print_missing_step(
    prefix: &str,
    step: u64,
    a_missing: bool,
    b_missing: bool,
) -> CommandExitCode {
    let a_has_step = !a_missing;
    let b_has_step = !b_missing;
    println!(
        "MISSING_STEP {prefix}step={step}  a_has_step={a_has_step}  b_has_step={b_has_step}  (zoom window did not cover this step on at least one side)"
    );
    CommandExitCode::new(EXIT_MISSING_STEP)
}

fn print_corrupt_zoom(a_error: Option<String>, b_error: Option<String>) -> CommandExitCode {
    let describe = |e: Option<String>| e.unwrap_or_else(|| "ok".into());
    println!(
        "CORRUPT_TRACE  a: {}  b: {}  (zoom file damaged; widening the window will not help)",
        describe(a_error),
        describe(b_error)
    );
    CommandExitCode::new(EXIT_CORRUPT_TRACE)
}

/// `diff zoom --unit`: the SPU snapshot diff, rendered as the PPU one is.
fn spu_zoom(
    a_bytes: &[u8],
    b_bytes: &[u8],
    unit: cellgov_event::UnitId,
    step: u64,
) -> CommandExitCode {
    use cellgov_compare::{spu_zoom_lookup, SpuZoomLookup};
    let name = cellgov_compare::StateStream::Spu(unit);
    match spu_zoom_lookup(a_bytes, b_bytes, unit, step) {
        SpuZoomLookup::Found {
            a_pc, b_pc, diffs, ..
        } => {
            let rows: Vec<String> = diffs
                .iter()
                .map(|d| {
                    format!(
                        "{:<9}  a=0x{:032x}  b=0x{:032x}",
                        d.field.to_string(),
                        d.a,
                        d.b
                    )
                })
                .collect();
            print_zoom_found(&format!("unit={name} "), step, a_pc, b_pc, &rows)
        }
        SpuZoomLookup::MissingStep {
            a_missing,
            b_missing,
            ..
        } => print_missing_step(&format!("unit={name} "), step, a_missing, b_missing),
        SpuZoomLookup::CorruptTrace { a_error, b_error } => print_corrupt_zoom(a_error, b_error),
    }
}
