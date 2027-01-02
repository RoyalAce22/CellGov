//! Collects the evidence for `dev ppu-coverage-gen`.

use std::path::{Path, PathBuf};

use cellgov_compare::hardware_capture::{
    capture_directories, HardwareCaptureError, OBSERVATION_FILE,
};
use cellgov_compare::micro_suite::{MicroSuite, SuiteEntry, SuiteError, CASES_FILE};
use cellgov_fuzz::ppu_census::{parse_census_record, PpuCensusRecordError};
use cellgov_fuzz::ppu_coverage::{
    console_case_units, coverage_rows, reference_files, render_coverage, PpuCoverageEvidence,
};
use cellgov_fuzz::ppu_reference::PpuReferenceCampaignError;
use cellgov_testkit::console_cases::{parse_table, CaseTableError};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The PPU reference files, from the repository root.
const REFERENCE_DIR: &str = "crates/cellgov_fuzz/tests/fixtures/ppu_reference";

/// The prefix of a PPU probe's directory name.
const PPU_PROBE_PREFIX: &str = "ppu_";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ppu-coverage-gen",
    lines: &["cellgov dev ppu-coverage-gen"],
};

/// `cellgov dev ppu-coverage-gen`
#[derive(Debug, clap::Args)]
pub(crate) struct PpuCoverageGenArgs {
    /// The census record to read.
    #[arg(
        long,
        value_name = "PATH",
        default_value = "docs/reference/ppu/census.json"
    )]
    pub census: PathBuf,
    /// The coverage table to write.
    #[arg(
        long,
        value_name = "PATH",
        default_value = "docs/reference/ppu/coverage.md"
    )]
    pub output: PathBuf,
}

impl ReadsGlobals for PpuCoverageGenArgs {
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
    args: &PpuCoverageGenArgs,
    _globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let body = render(Path::new("."), &args.census)
        .map_err(|error| CommandError::failed(format!("ppu-coverage-gen: {error}")))?;
    std::fs::write(&args.output, body).map_err(|error| {
        CommandError::failed(format!(
            "ppu-coverage-gen: write {}: {error}",
            args.output.display()
        ))
    })?;
    println!("ppu-coverage-gen: wrote {}", args.output.display());
    Ok(CommandExitCode::SUCCESS)
}

/// An evidence file the table cannot be built from.
#[derive(Debug, thiserror::Error)]
pub(crate) enum PpuCoverageGenError {
    /// A file or directory could not be read.
    #[error("{}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// The census record does not parse.
    #[error("{}: {source}", path.display())]
    Census {
        path: PathBuf,
        #[source]
        source: PpuCensusRecordError,
    },
    /// The microtest suite could not be read.
    #[error(transparent)]
    Suite(#[from] SuiteError),
    /// The reference directory could not be read.
    #[error(transparent)]
    Reference(#[from] PpuReferenceCampaignError),
    /// A probe's case table does not parse. The `case` field names the test.
    /// For a family case, row 1 means the first row of that case's own table.
    #[error("{} ({case}): {source}", path.display())]
    CaseTable {
        path: PathBuf,
        case: String,
        #[source]
        source: CaseTableError,
    },
    /// A probe's capture directories could not be listed.
    #[error(transparent)]
    Capture(#[from] HardwareCaptureError),
}

fn read_error(path: &Path) -> impl FnOnce(std::io::Error) -> PpuCoverageGenError {
    let path = path.to_path_buf();
    move |source| PpuCoverageGenError::Read { path, source }
}

/// The coverage table from the evidence under `root`, with the census
/// record at `census` (relative to `root` when relative).
///
/// # Errors
///
/// Returns [`PpuCoverageGenError`] when an evidence file cannot be read
/// or does not parse.
pub(crate) fn render(root: &Path, census: &Path) -> Result<String, PpuCoverageGenError> {
    let census_path = root.join(census);
    let census_text = std::fs::read_to_string(&census_path).map_err(read_error(&census_path))?;
    let census =
        parse_census_record(&census_text).map_err(|source| PpuCoverageGenError::Census {
            path: census_path,
            source,
        })?;
    let reference_files = reference_files(&root.join(REFERENCE_DIR))?;
    let cases = captured_case_words(&MicroSuite::at(root))?;
    let evidence = PpuCoverageEvidence {
        reference_files,
        console_cases: console_case_units(cases.iter().map(Vec::as_slice)),
        census: Some(census),
    };
    let rows = coverage_rows(&evidence);
    Ok(render_coverage(&rows, evidence.census.as_ref()))
}

/// The words of every case of every PPU probe in `suite` that holds a
/// case table and a console capture.
fn captured_case_words(suite: &MicroSuite) -> Result<Vec<Vec<u32>>, PpuCoverageGenError> {
    let mut words = Vec::new();
    for entry in suite.microtests()? {
        if !entry.id.starts_with(PPU_PROBE_PREFIX) {
            continue;
        }
        let table = entry.dir.join(CASES_FILE);
        if !table.is_file() || !has_capture(&entry)? {
            continue;
        }
        let text = entry.case_table()?;
        let cases = parse_table(&text).map_err(|source| PpuCoverageGenError::CaseTable {
            path: table,
            case: entry.id.clone(),
            source,
        })?;
        words.extend(cases.into_iter().map(|case| case.words));
    }
    Ok(words)
}

/// Checks for a probe observation.
///
/// # Errors
///
/// Returns a capture error if `capture_directories` fails to list the probe's captures.
fn has_capture(entry: &SuiteEntry) -> Result<bool, PpuCoverageGenError> {
    Ok(capture_directories(entry)?
        .iter()
        .any(|capture| capture.join(OBSERVATION_FILE).is_file()))
}

#[cfg(test)]
#[path = "tests/ppu_coverage_gen_tests.rs"]
mod tests;
