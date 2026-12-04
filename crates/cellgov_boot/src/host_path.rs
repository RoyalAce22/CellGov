//! The one rule that joins a manifest host path onto its base, for
//! `[content]` entries and `[[fs.mounts]]` entries alike.

use std::path::{Path, PathBuf};

/// Resolve the manifest host path `raw` against `base`. Pure path
/// arithmetic, no I/O.
///
/// A leading `/` makes `raw` absolute on every host. Any other `raw`
/// joins onto `base`. `Path::is_absolute` is not the test, because on
/// Windows `/abs/path` is drive-relative, so its answer depends on the
/// host. Each caller refuses a Windows-shape path before it resolves it.
pub(crate) fn resolve_host_path(base: &Path, raw: &str) -> PathBuf {
    if raw.starts_with('/') {
        PathBuf::from(raw)
    } else {
        base.join(raw)
    }
}

#[cfg(test)]
#[path = "tests/host_path_tests.rs"]
mod tests;
