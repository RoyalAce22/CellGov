//! Shared boot anchor paths for `dev record-anchors` and `boot bench`.

use std::path::{Path, PathBuf};
use std::sync::Once;

use crate::cli::title::DEFAULT_TITLE_REGISTRY_DIR;
use cellgov_boot::manifest::CellKey;
pub(crate) use cellgov_boot::manifest::{
    boot_anchor_path_in, cell_anchor_dir_in, cell_cross_runner_dir_in,
    cross_runner_summary_path_in, CROSS_RUNNER_SUMMARY_FILE,
};

/// The committed fixture tree, relative to the workspace root.
pub(crate) const DEFAULT_FIXTURES_DIR: &str = "tests/fixtures";

/// Returns the workspace root from build time, or the current directory in a build
/// that trims the builder's paths.
///
/// If the root has no registry or no fixture directory, the first call names the
/// absent one on stderr. Some readers of the root take an absent directory as an
/// empty one. Before you treat an anchor as absent, check that the fixture
/// directory exists.
pub(crate) fn workspace_root() -> PathBuf {
    static CHECKED: Once = Once::new();
    let root = build_root();
    CHECKED.call_once(|| {
        if let Some(absent) = absent_checkout_dir(&root) {
            eprintln!("{}", absent_checkout_notice(&absent, cfg!(trimmed_paths)));
        }
    });
    root
}

/// The line that says `absent` is not present, and gives the remedy.
///
/// The remedy depends on `trimmed`: only a build that trims paths takes the
/// current directory as the workspace root.
fn absent_checkout_notice(absent: &Path, trimmed: bool) -> String {
    let remedy = if trimmed {
        "run it in the root of a CellGov checkout"
    } else {
        "it looks in the checkout that it was built in, so build it in one that is present"
    };
    format!(
        "cellgov: {} is not present, so this program finds no title manifest or committed \
         anchor there; {remedy}",
        absent.display()
    )
}

/// The registry of `root` if it is absent, else the fixture directory if that is
/// absent.
fn absent_checkout_dir(root: &Path) -> Option<PathBuf> {
    [root.join(DEFAULT_TITLE_REGISTRY_DIR), fixtures_dir(root)]
        .into_iter()
        .find(|dir| !dir.is_dir())
}

fn build_root() -> PathBuf {
    #[cfg(not(trimmed_paths))]
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    #[cfg(trimmed_paths)]
    let root = PathBuf::from(".");
    root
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
