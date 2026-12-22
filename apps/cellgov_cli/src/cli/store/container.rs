//! What `firmware install`, `title install`, and `self decrypt` share:
//! the container they map, the figures they print, and the operator's
//! vault.

use std::path::Path;

use cellgov_terminal::caps::{RenderFlags, TermCaps};

/// Caps output at plain when the firmware section trace writes to stderr.
/// An in-place progress bar would overwrite the trace.
pub(crate) fn install_caps(render: RenderFlags) -> TermCaps {
    cap_for_trace(render.caps(), cellgov_install::sce::section_trace_enabled())
}

fn cap_for_trace(caps: TermCaps, section_trace: bool) -> TermCaps {
    if section_trace {
        caps.capped_at_plain()
    } else {
        caps
    }
}

pub(crate) fn container_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Maps a container for a sequential read.
///
/// Read the mapped container in sequence so the host can evict pages as needed.
///
/// # Errors
///
/// Returns an error if the host cannot map `path`.
pub(crate) fn map_container(
    path: &Path,
) -> Result<filebuffer::FileBuffer, crate::cli::exit::CommandError> {
    filebuffer::FileBuffer::open(path).map_err(|error| {
        crate::cli::exit::CommandError::failed(format!("failed to map {}: {error}", path.display()))
    })
}

/// Converts a byte count to mebibytes for the install banner.
pub(crate) fn megabytes(len: usize) -> f64 {
    len as f64 / (1024.0 * 1024.0)
}

pub(crate) fn vault(
    store: &Path,
) -> Result<cellgov_install::keys::KeyVault, crate::cli::exit::CommandError> {
    cellgov_install::keys::KeyVault::load_for_vfs(store)
        .map_err(|error| crate::cli::exit::CommandError::failed(error.to_string()))
}

#[cfg(test)]
#[path = "tests/container_tests.rs"]
mod tests;
