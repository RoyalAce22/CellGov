//! The workspace root for test code.
//!
//! Every crate, app and bridge sits two levels below the workspace root,
//! so this crate's own manifest directory locates the root for every
//! caller.

use std::path::Path;

/// The workspace root of this checkout.
pub fn workspace_root() -> &'static Path {
    // Total: the input is this package's compile-time directory, which
    // ends in `crates/cellgov_testkit`, and `Path::parent` is `None` only
    // for an empty path or one that ends in a root or prefix.
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("invariant: the testkit manifest dir ends in crates/cellgov_testkit")
}
