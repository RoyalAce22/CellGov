//! Where the store commands read the title registry.

use std::path::PathBuf;

/// Uses the compiled-in workspace root, which also locates the committed anchors.
pub(crate) fn registry_dir() -> PathBuf {
    crate::paths::workspace_root().join(crate::cli::title::DEFAULT_TITLE_REGISTRY_DIR)
}
