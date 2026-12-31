//! Where the store commands read the title registry.

use std::path::PathBuf;

/// Resolves the registry from [`crate::paths::workspace_root`], as the committed
/// anchors do.
pub(crate) fn registry_dir() -> PathBuf {
    crate::paths::workspace_root().join(crate::cli::title::DEFAULT_TITLE_REGISTRY_DIR)
}
