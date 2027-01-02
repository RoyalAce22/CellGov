//! `dev fuzz ppu-reference`: replay every PPU reference file in a
//! directory and report the units with no file.

use std::fmt::Write as _;
use std::path::PathBuf;

use clap::Args;

use cellgov_fuzz::ppu_reference::{
    run_reference_directory, PpuReferenceCampaign, PpuReferenceCompleteness,
    PpuReferenceFileOutcome, PpuReferenceFileRun, PpuReferenceReplay,
};

use super::error::FuzzCliError;
use super::host::write_stdout;
use crate::cli::exit::CommandExitCode;
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The outcomes `dev fuzz ppu-reference` has beyond the shared 0-5 contract.
const PPU_REFERENCE_EXIT_CODES: &str = "Exit codes particular to this command:
  1   a file did not parse or replay, a vector differed from its expected
      end, or the directory's files and pending list do not give every
      PPU unit exactly one file or one pending entry; also the shared
      failed-operation status when DIR could not be read
  141 stdout was closed by a downstream reader";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz ppu-reference",
    lines: &["cellgov dev fuzz ppu-reference crates/cellgov_fuzz/tests/fixtures/ppu_reference"],
};

/// A directory of PPU reference files to replay.
#[derive(Debug, Args)]
#[command(after_help = PPU_REFERENCE_EXIT_CODES)]
pub(crate) struct FuzzPpuReferenceArgs {
    /// Directory of reference files and their pending list.
    #[arg(value_name = "DIR")]
    pub dir: PathBuf,
}

impl ReadsGlobals for FuzzPpuReferenceArgs {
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
    args: &FuzzPpuReferenceArgs,
    _globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    let campaign = run_reference_directory(&args.dir)?;
    write_stdout(&render_ppu_reference(&campaign))?;
    Ok(campaign_exit_code(&campaign))
}

/// Success for a clean campaign; failure for any mismatch or gap.
pub(super) fn campaign_exit_code(campaign: &PpuReferenceCampaign) -> CommandExitCode {
    if campaign.is_clean() {
        CommandExitCode::SUCCESS
    } else {
        CommandExitCode::new(exit_codes::FAILED)
    }
}

/// The campaign's lines: one per vector or refused file, one summary,
/// then one per gap.
pub(super) fn render_ppu_reference(campaign: &PpuReferenceCampaign) -> String {
    let mut text = String::new();
    let mut failing = 0usize;
    for run in &campaign.files {
        failing += render_file_run(&mut text, run);
    }
    render_summary(&mut text, campaign, failing);
    render_gaps(&mut text, &campaign.completeness);
    text
}

/// Writes one file's lines and returns its failing count. A refused file
/// counts as one failure.
fn render_file_run(text: &mut String, run: &PpuReferenceFileRun) -> usize {
    let unit = run.unit.as_deref().unwrap_or("none");
    match &run.outcome {
        PpuReferenceFileOutcome::Single(replay) => {
            let matched = render_vector(text, &run.file, unit, "single", replay);
            usize::from(!matched)
        }
        PpuReferenceFileOutcome::Set(replays) => {
            let mut failing = 0usize;
            for replay in replays {
                let matched = render_vector(text, &run.file, unit, &replay.name, &replay.replay);
                failing += usize::from(!matched);
            }
            failing
        }
        PpuReferenceFileOutcome::Refused(error) => {
            let _ = writeln!(
                text,
                "fuzz ppu-reference: {} unit={unit} refused: {error}",
                run.file
            );
            1
        }
    }
}

/// Writes one vector's line and returns whether it matched.
fn render_vector(
    text: &mut String,
    file: &str,
    unit: &str,
    name: &str,
    replay: &PpuReferenceReplay,
) -> bool {
    let matched = replay.is_match();
    let verdict = if matched { "match" } else { "differs" };
    let differences = replay
        .comparisons
        .iter()
        .flat_map(|comparison| &comparison.differences)
        .map(|difference| format!("{:?}", difference.field))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(",");
    let excluded = replay
        .comparisons
        .first()
        .map_or(0, |comparison| comparison.unrepresented.len());
    let paths = if replay.internal_divergence.is_some() {
        "diverge"
    } else {
        "agree"
    };
    let _ = writeln!(
        text,
        "fuzz ppu-reference: {file} {name} unit={unit} {verdict} differences=[{differences}] \
         paths={paths} excluded={excluded}"
    );
    matched
}

fn render_summary(text: &mut String, campaign: &PpuReferenceCampaign, failing: usize) {
    let completeness = &campaign.completeness;
    let _ = writeln!(
        text,
        "fuzz ppu-reference: {} file(s), {} vector(s), {failing} failing; units={} \
         covered={} pending={} missing={} duplicated={} unowned={} stale_pending={} \
         unknown_pending={}",
        campaign.files.len(),
        campaign.vectors(),
        completeness.units,
        completeness.covered,
        completeness.pending,
        completeness.missing.len(),
        completeness.duplicated.len(),
        completeness.unowned.len(),
        completeness.stale_pending.len(),
        completeness.unknown_pending.len(),
    );
}

fn render_gaps(text: &mut String, completeness: &PpuReferenceCompleteness) {
    for unit in &completeness.missing {
        let _ = writeln!(text, "fuzz ppu-reference: missing {unit}");
    }
    for (unit, files) in &completeness.duplicated {
        let _ = writeln!(
            text,
            "fuzz ppu-reference: duplicated {unit} in {}",
            files.join(", ")
        );
    }
    for file in &completeness.unowned {
        let _ = writeln!(text, "fuzz ppu-reference: unowned {file}");
    }
    for unit in &completeness.stale_pending {
        let _ = writeln!(text, "fuzz ppu-reference: stale pending {unit}");
    }
    for entry in &completeness.unknown_pending {
        let _ = writeln!(text, "fuzz ppu-reference: unknown pending {entry}");
    }
}
