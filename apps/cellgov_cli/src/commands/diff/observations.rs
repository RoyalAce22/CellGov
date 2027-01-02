//! `cellgov diff observations`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, OutputFormat, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::self_load::load_file;

use super::exit_status::EXIT_SCHEME_MISMATCH;

/// The outcomes `diff observations` has beyond the shared 0-5 contract.
const EXIT_CODES: &str = "Exit codes particular to this command:
  32  the two observations hold state hashes of two schemes and no
      compared field diverged, so the hashes were not compared";

pub(super) const EXAMPLES: Examples = Examples {
    path: "diff observations",
    lines: &["cellgov diff observations cellgov.json rpcs3.json"],
};

/// `cellgov diff observations`
#[derive(Debug, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct ObservationsArgs {
    /// First observation JSON.
    #[arg(value_name = "A.json")]
    pub a: String,
    /// Second observation JSON.
    #[arg(value_name = "B.json")]
    pub b: String,
}

impl ReadsGlobals for ObservationsArgs {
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

/// Diff two JSON-encoded [`cellgov_compare::Observation`] files.
///
/// # Errors
///
/// Returns an error if the command cannot load an input.
pub(super) fn run(
    args: &ObservationsArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let (a_path, b_path) = (args.a.as_str(), args.b.as_str());
    let a_bytes = load_file(a_path)?;
    let b_bytes = load_file(b_path)?;
    let a = serde_json::from_slice(&a_bytes)
        .map_err(|error| CommandError::failed(format!("parse {a_path}: {error}")))?;
    let b = serde_json::from_slice(&b_bytes)
        .map_err(|error| CommandError::failed(format!("parse {b_path}: {error}")))?;

    let result = cellgov_compare::compare_observations(&a, &b);
    for line in result.identity_report(a_path, b_path) {
        eprintln!("{line}");
    }
    match globals.format {
        OutputFormat::Human => {
            print!(
                "{}",
                cellgov_compare::format_observation_compare_human(&result)
            );
        }
        OutputFormat::Json => {
            println!(
                "{}",
                cellgov_compare::format_observation_compare_json(&result).map_err(|error| {
                    CommandError::failed(format!("compare: encode cross-runner JSON: {error}"))
                })?
            );
        }
    }
    // Send diagnostics to stderr so stdout stays a single JSON document.
    if result.is_vacuous() {
        eprintln!("WARN: both observations carry zero memory regions; nothing was compared");
    }
    if let Some((sa, sb)) = result.cross_runner_step_note() {
        eprintln!(
            "NOTE: step counts differ ({sa} vs {sb}); cross-runner comparison between '{}' and '{}' does not require matching step counts",
            result.a_runner, result.b_runner,
        );
    }
    Ok(CommandExitCode::new(if result.has_divergence() {
        exit_codes::FAILED
    } else if result.scheme_mismatch().is_some() {
        EXIT_SCHEME_MISMATCH
    } else {
        0
    }))
}
