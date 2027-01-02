//! `dev fuzz spu-reference`: replay every SPU reference file in a
//! directory and report the units with no file.

use std::fmt::Write as _;
use std::path::PathBuf;

use clap::Args;

use cellgov_fuzz::spu_reference::{
    run_reference_directory, SpuReferenceCampaign, SpuReferenceFileOutcome,
};

use super::error::FuzzCliError;
use super::host::write_stdout;
use crate::cli::exit::CommandExitCode;
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The outcomes `dev fuzz spu-reference` has beyond the shared 0-5 contract.
const SPU_REFERENCE_EXIT_CODES: &str = "Exit codes particular to this command:
  1   a file did not parse or replay, a vector differed from its expected
      end, or the directory's files and pending list do not give every
      SPU unit exactly one file or one pending entry; also the shared
      failed-operation status when DIR could not be read
  141 stdout was closed by a downstream reader";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz spu-reference",
    lines: &["cellgov dev fuzz spu-reference crates/cellgov_fuzz/tests/fixtures/spu_reference"],
};

/// A directory of SPU reference files to replay.
#[derive(Debug, Args)]
#[command(after_help = SPU_REFERENCE_EXIT_CODES)]
pub(crate) struct FuzzSpuReferenceArgs {
    /// Directory of reference files and their pending list.
    #[arg(value_name = "DIR")]
    pub dir: PathBuf,
}

impl ReadsGlobals for FuzzSpuReferenceArgs {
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

/// Replays the directory, prints one line per vector and the
/// completeness verdict, and fails on any mismatch or gap.
pub(super) fn run(
    args: &FuzzSpuReferenceArgs,
    _globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    let campaign = run_reference_directory(&args.dir)?;
    write_stdout(&render_spu_reference(&campaign))?;
    Ok(if campaign.is_clean() {
        CommandExitCode::SUCCESS
    } else {
        CommandExitCode::new(exit_codes::FAILED)
    })
}

/// The campaign's lines: one per vector or refused file, one summary,
/// then one per gap.
pub(super) fn render_spu_reference(campaign: &SpuReferenceCampaign) -> String {
    let mut text = String::new();
    let mut vectors = 0usize;
    let mut mismatched = 0usize;
    for run in &campaign.files {
        let unit = run.unit.as_deref().unwrap_or("none");
        let mut vector =
            |name: &str, matched: bool, differences: String, unchosen: String, excluded: usize| {
                vectors += 1;
                let verdict = if matched {
                    "match"
                } else {
                    mismatched += 1;
                    "differs"
                };
                let _ = writeln!(
                text,
                "fuzz spu-reference: {} {name} unit={unit} {verdict} differences=[{differences}] \
                 unchosen=[{unchosen}] excluded={excluded}",
                run.file
            );
            };
        match &run.outcome {
            SpuReferenceFileOutcome::Single(replay) => {
                let comparison = &replay.comparison;
                vector(
                    "single",
                    comparison.is_match(),
                    join(comparison.differences.iter()),
                    String::new(),
                    comparison.unrepresented.len(),
                );
            }
            SpuReferenceFileOutcome::Set(replays) => {
                for replay in replays {
                    let comparison = &replay.comparison;
                    vector(
                        &replay.name,
                        comparison.is_match(),
                        join(comparison.differences.iter()),
                        join(comparison.unchosen.iter()),
                        comparison.unrepresented.len(),
                    );
                }
            }
            SpuReferenceFileOutcome::Refused(error) => {
                mismatched += 1;
                let _ = writeln!(
                    text,
                    "fuzz spu-reference: {} unit={unit} refused: {error}",
                    run.file
                );
            }
        }
    }
    let completeness = &campaign.completeness;
    let _ = writeln!(
        text,
        "fuzz spu-reference: {} file(s), {vectors} vector(s), {mismatched} failing; units={} \
         covered={} pending={} missing={} duplicated={} unowned={} stale_pending={} \
         unknown_pending={}",
        campaign.files.len(),
        completeness.units,
        completeness.covered,
        completeness.pending,
        completeness.missing.len(),
        completeness.duplicated.len(),
        completeness.unowned.len(),
        completeness.stale_pending.len(),
        completeness.unknown_pending.len(),
    );
    for unit in &completeness.missing {
        let _ = writeln!(text, "fuzz spu-reference: missing {unit}");
    }
    for (unit, files) in &completeness.duplicated {
        let _ = writeln!(
            text,
            "fuzz spu-reference: duplicated {unit} in {}",
            files.join(", ")
        );
    }
    for file in &completeness.unowned {
        let _ = writeln!(text, "fuzz spu-reference: unowned {file}");
    }
    for unit in &completeness.stale_pending {
        let _ = writeln!(text, "fuzz spu-reference: stale pending {unit}");
    }
    for entry in &completeness.unknown_pending {
        let _ = writeln!(text, "fuzz spu-reference: unknown pending {entry}");
    }
    text
}

fn join<T: std::fmt::Debug>(items: impl Iterator<Item = T>) -> String {
    items
        .map(|item| format!("{item:?}"))
        .collect::<Vec<_>>()
        .join(",")
}
