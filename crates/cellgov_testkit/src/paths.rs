//! Locates the workspace root from the testkit manifest directory.

use std::path::Path;

/// The workspace root of this checkout.
pub fn workspace_root() -> &'static Path {
    // The manifest directory ends in `crates/cellgov_testkit`, so it has two parents.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("invariant: the testkit manifest dir ends in crates/cellgov_testkit")
}
