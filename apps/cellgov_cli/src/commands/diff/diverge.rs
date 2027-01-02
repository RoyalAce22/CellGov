//! `cellgov diff diverge`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::self_load::load_file;

use super::exit_status::{EXIT_CORRUPT_TRACE, EXIT_SCHEME_MISMATCH};

/// The outcomes `diff diverge` has beyond the shared 0-5 contract.
const EXIT_CODES: &str = "Exit codes particular to this command:
  31  a trace failed to decode, so nothing past the cut was compared
  32  the two traces hold state hashes of two schemes, so no record was
      compared";

pub(super) const EXAMPLES: Examples = Examples {
    path: "diff diverge",
    lines: &["cellgov diff diverge cellgov.state rpcs3.state"],
};

/// `cellgov diff diverge`
#[derive(Debug, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct DivergeArgs {
    /// First state capture.
    #[arg(value_name = "A.state")]
    pub a: String,
    /// Second state capture.
    #[arg(value_name = "B.state")]
    pub b: String,
}

impl ReadsGlobals for DivergeArgs {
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

/// Streaming scan of two per-step state-trace files.
///
/// # Exit status
///
/// - Status 0 means every `PpuStateHash` and `SpuStateHash` record
///   matches, stream by stream.
/// - Status 1 means a stream's step or length differs.
/// - [`EXIT_CORRUPT_TRACE`] means a trace failed to decode before the
///   scan finished. The scan prints no verdict for that file.
/// - [`EXIT_SCHEME_MISMATCH`] means the two traces hold state hashes of
///   two schemes, so the scan compares no record.
///
/// # Errors
///
/// Returns an error if a trace file cannot be read.
pub(super) fn run(args: &DivergeArgs, _globals: &Globals) -> Result<CommandExitCode, CommandError> {
    use cellgov_compare::{diverge, DivergeField, DivergeReport, TraceDecodeError};
    let (a_path, b_path) = (args.a.as_str(), args.b.as_str());
    let a_bytes = load_file(a_path)?;
    let b_bytes = load_file(b_path)?;
    report_trace_identity(&a_bytes, a_path, &b_bytes, b_path);
    match diverge(&a_bytes, &b_bytes) {
        DivergeReport::SchemeMismatch { kind, a, b } => {
            println!(
                "SCHEME_MISMATCH  kind={kind} a_scheme=0x{a:016x} b_scheme=0x{b:016x}  (the two captures hold state hashes of two schemes; no record was compared)"
            );
            Ok(CommandExitCode::new(EXIT_SCHEME_MISMATCH))
        }
        DivergeReport::Identical { count } => {
            println!("IDENTICAL  {count} state-hash records matched");
            if count == 0 {
                eprintln!(
                    "WARN: zero state-hash records matched; trace files may be empty or truncated"
                );
            }
            Ok(CommandExitCode::SUCCESS)
        }
        DivergeReport::Differs {
            stream,
            step,
            a_pc,
            b_pc,
            a_hash,
            b_hash,
            field,
        } => {
            let field_str = match field {
                DivergeField::Pc => "pc",
                DivergeField::Hash => "hash",
            };
            println!(
                "DIVERGE step={step} unit={stream} field={field_str}  a_pc=0x{a_pc:x} b_pc=0x{b_pc:x}  a_hash=0x{a_hash:x} b_hash=0x{b_hash:x}"
            );
            Ok(CommandExitCode::new(exit_codes::FAILED))
        }
        DivergeReport::LengthDiffers {
            stream,
            common_count,
            a_count,
            b_count,
        } => {
            println!(
                "LENGTH_DIFFERS  unit={stream}  common={common_count}  a={a_count}  b={b_count}  ({a_path} vs {b_path})"
            );
            Ok(CommandExitCode::new(exit_codes::FAILED))
        }
        DivergeReport::CorruptTrace {
            common_count,
            a_error,
            b_error,
        } => {
            let describe =
                |e: Option<TraceDecodeError>| e.map_or_else(|| "ok".into(), |e| e.to_string());
            println!(
                "CORRUPT_TRACE  common={common_count}  a: {}  b: {}  (a state file failed to decode; the {common_count} records before the cut matched and nothing past it was compared)",
                describe(a_error),
                describe(b_error)
            );
            Ok(CommandExitCode::new(EXIT_CORRUPT_TRACE))
        }
    }
}

fn report_trace_identity(a: &[u8], a_path: &str, b: &[u8], b_path: &str) {
    for line in cellgov_compare::cross_trace_identity_warning(
        cellgov_compare::trace_identity(a),
        a_path,
        cellgov_compare::trace_identity(b),
        b_path,
    ) {
        eprintln!("{line}");
    }
}
