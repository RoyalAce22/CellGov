//! The result that `dev fuzz census` and `dev fuzz census-merge` write.

use std::path::Path;

use cellgov_fuzz::decode_census::DecodeCensusArtifact;

use super::error::FuzzCliError;
use super::host::write_stdout;
use super::outcome::{render_census_summary, CensusSummary};
use crate::cli::exit::CommandExitCode;

/// Writes the artifact to `output` and prints its summary, or prints the
/// artifact when `output` is `None`.
pub(super) fn finish(
    artifact: DecodeCensusArtifact,
    command: &'static str,
    elapsed_seconds: u64,
    output: Option<&Path>,
) -> Result<CommandExitCode, FuzzCliError> {
    let summary = CensusSummary {
        command,
        words: artifact.domain.count,
        classes: artifact.classes,
        primary_zero_decoded: artifact.primary_zero_decoded(),
        findings: artifact.findings(),
        elapsed_seconds,
        output: output.map(Path::to_path_buf),
    };
    let json = serde_json::to_string_pretty(&artifact)?;
    if let Some(path) = output {
        std::fs::write(path, json).map_err(|source| FuzzCliError::Write {
            path: path.to_path_buf(),
            source,
        })?;
        write_stdout(&render_census_summary(&summary))?;
    } else {
        write_stdout(&json)?;
        write_stdout("\n")?;
    }
    Ok(summary.exit_code())
}
