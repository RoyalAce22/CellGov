//! Where the store commands read the title registry.

use std::path::PathBuf;

/// Resolves the registry from the compiled-in workspace root.
/// The committed anchors use the same root.
pub(crate) fn registry_dir() -> PathBuf {
    crate::paths::workspace_root().join(crate::cli::title::DEFAULT_TITLE_REGISTRY_DIR)
}
