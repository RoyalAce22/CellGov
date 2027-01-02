//! `cellgov dev relations-check` -- a fused form's result states checked
//! against the SPU sequence-relation catalog.

use std::fmt::Write as _;
use std::path::PathBuf;

use cellgov_fuzz::spu::{check_fused_results, FusedResult, FusedResultVerdict};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// What `dev relations-check` reads and reports.
const RELATIONS_CHECK_NOTE: &str = "Input:
  FILE holds result states. Each entry names a catalog row, a register
  assignment, a start state, and the state a fused form leaves from it;
  docs/reference/spu/sequence_relations.md gives the form. The command
  runs the row's sequence A from each start state and compares the
  complete observed state. It runs nothing from the file. A result state
  that differs gives status 4.";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev relations-check",
    lines: &["cellgov dev relations-check fused_results.json"],
};

/// `cellgov dev relations-check`
#[derive(Debug, clap::Args)]
#[command(after_help = RELATIONS_CHECK_NOTE)]
pub(crate) struct RelationsCheckArgs {
    /// The result-state file.
    #[arg(value_name = "FILE")]
    pub path: PathBuf,
}

impl ReadsGlobals for RelationsCheckArgs {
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

pub(super) fn run(
    args: &RelationsCheckArgs,
    _globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let text = std::fs::read_to_string(&args.path).map_err(|error| {
        CommandError::failed(format!(
            "relations-check: read {}: {error}",
            args.path.display()
        ))
    })?;
    let results = check_fused_results(&text).map_err(|error| {
        CommandError::failed(format!("relations-check: {}: {error}", args.path.display()))
    })?;
    let (report, code) = outcome(&results);
    print!("{report}");
    Ok(code)
}

/// Returns exit status 4 if any result diverges.
fn outcome(results: &[FusedResult]) -> (String, CommandExitCode) {
    let mut out = String::new();
    let (mut matched, mut diverged, mut inapplicable) = (0, 0, 0);
    for result in results {
        let _ = write!(
            out,
            "relations-check: {} {:?}: ",
            result.name, result.relation
        );
        let _ = match &result.verdict {
            FusedResultVerdict::Match => {
                matched += 1;
                writeln!(out, "match")
            }
            FusedResultVerdict::Inapplicable => {
                inapplicable += 1;
                writeln!(
                    out,
                    "inapplicable, the start state is outside the precondition"
                )
            }
            FusedResultVerdict::Diverged {
                first_component,
                registers,
            } => {
                diverged += 1;
                let registers: Vec<String> = registers
                    .iter()
                    .map(|register| format!("r{register}"))
                    .collect();
                if registers.is_empty() {
                    writeln!(out, "diverges in {first_component:?}")
                } else {
                    writeln!(
                        out,
                        "diverges in {first_component:?} ({})",
                        registers.join(", ")
                    )
                }
            }
        };
    }
    let _ = writeln!(
        out,
        "relations-check: {} result state(s): {matched} match, {diverged} diverge, \
         {inapplicable} inapplicable",
        results.len()
    );
    let code = if diverged == 0 {
        CommandExitCode::SUCCESS
    } else {
        CommandExitCode::new(exit_codes::DIVERGED)
    };
    (out, code)
}

#[cfg(test)]
#[path = "tests/relations_check_tests.rs"]
mod tests;
