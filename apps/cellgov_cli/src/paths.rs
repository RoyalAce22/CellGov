//! Shared boot anchor paths for `dev record-anchors` and `boot bench`.
//! The title manifest sets the cap and checkpoint for each cell.

use std::path::{Path, PathBuf};

use cellgov_boot::manifest::CellKey;
pub(crate) use cellgov_boot::manifest::{
    boot_anchor_path_in, cell_anchor_dir_in, cell_cross_runner_dir_in,
    cross_runner_summary_path_in, CROSS_RUNNER_SUMMARY_FILE,
};

/// The committed fixture tree, relative to the workspace root.
pub(crate) const DEFAULT_FIXTURES_DIR: &str = "tests/fixtures";

/// Returns the workspace root from build time.
/// Check that the path exists before treating a missing anchor as unrecorded.
pub(crate) fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub(crate) fn fixtures_dir(root: &Path) -> PathBuf {
    root.join("tests").join("fixtures")
}

pub(crate) fn boot_anchor_path(root: &Path, content_id: &str, cell: &CellKey) -> PathBuf {
    boot_anchor_path_in(&fixtures_dir(root), content_id, cell)
}

/// Append-only record of every anchor recorded for this cell.
pub(crate) fn history_path(root: &Path, content_id: &str, cell: &CellKey) -> PathBuf {
    cell_anchor_dir_in(&fixtures_dir(root), content_id, cell).join("boot_history.jsonl")
}

#[cfg(test)]
#[path = "tests/paths_tests.rs"]
mod tests;
