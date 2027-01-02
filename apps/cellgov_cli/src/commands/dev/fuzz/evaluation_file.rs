//! The stored results that `dev fuzz evaluate` writes and ranks against,
//! and that `dev fuzz compare` ranks.

use std::path::{Path, PathBuf};

use cellgov_fuzz::evaluation::EvaluationResults;

use super::error::FuzzCliError;

pub(super) fn read_results(path: &Path) -> Result<EvaluationResults, FuzzCliError> {
    let json = std::fs::read_to_string(path).map_err(|source| FuzzCliError::Read {
        what: "evaluation results",
        path: path.to_path_buf(),
        source,
    })?;
    Ok(EvaluationResults::parse_json(&json)?)
}

pub(super) fn write_results(
    path: &PathBuf,
    results: &EvaluationResults,
) -> Result<(), FuzzCliError> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent).map_err(|source| FuzzCliError::Write {
            path: path.clone(),
            source,
        })?;
    }
    let encoded = serde_json::to_vec_pretty(results)?;
    std::fs::write(path, encoded).map_err(|source| FuzzCliError::Write {
        path: path.clone(),
        source,
    })
}
