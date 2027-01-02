//! The flags and help notes that `firmware`, `title` and `keys` share.

use std::path::{Path, PathBuf};

use crate::cli::exit::CommandError;

/// `--output`, the store root the installers write under.
#[derive(Debug, Clone, clap::Args)]
pub(crate) struct VfsOutput {
    /// Store root (default: the directory enclosing the PS3 VFS root).
    #[arg(long, value_name = "DIR", conflicts_with = "vfs_root")]
    pub output: Option<PathBuf>,
}

/// Which of the shared statuses a `verify` command gives, and for what.
pub(crate) const VERIFY_EXIT_CODES: &str = "Exit codes:
  0   every recorded artefact matched
  4   the tree diverged from what its record holds";

/// The choice other than `--yes` that an uninstall names when it cannot prompt.
pub(crate) const DRY_RUN: &str = "--dry-run to see the plan";

impl VfsOutput {
    /// Returns the parent directory of the resolved PS3 VFS root when `--output` is absent.
    ///
    /// # Errors
    ///
    /// Returns an error if `--output` is absent and the command cannot resolve the PS3 VFS root.
    pub(crate) fn store_root(&self, vfs_flag: Option<&Path>) -> Result<PathBuf, CommandError> {
        match &self.output {
            Some(dir) => Ok(dir.clone()),
            None => crate::cli::store::read::store_root(vfs_flag),
        }
    }
}
