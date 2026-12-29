//! Selects a progress target from the boot anchor and the step cap.

use std::path::Path;

use cellgov_compare::bench::load_anchor;

use crate::paths::{boot_anchor_path, workspace_root};
use cellgov_boot::manifest::CellKey;

/// The step count `cell`'s committed anchor recorded.
///
/// Answers `None` when there is nothing to predict:
///
/// - `cell` is `None`;
/// - `retargeted`: an override moved the run off the anchor's trajectory;
/// - this binary can read no anchor.
///
/// An absent anchor is quiet. An anchor that is present and unreadable
/// or malformed also answers `None`, and reports itself on stderr.
pub(crate) fn anchor_finish_line(
    content_id: &str,
    cell: Option<&CellKey>,
    retargeted: bool,
) -> Option<u64> {
    if retargeted {
        return None;
    }
    anchor_steps_under(&workspace_root(), content_id, cell?)
}

/// Limits `finish_line` to the number of loop steps the cap still allows.
///
/// Returns `None` in any of these cases:
///
/// - No finish line was supplied.
/// - The finish line is zero.
/// - The cap allows no further steps.
pub(crate) fn within_cap(finish_line: Option<u64>, cap_remaining: u64) -> Option<u64> {
    finish_line
        .map(|steps| steps.min(cap_remaining))
        .filter(|&steps| steps > 0)
}

/// [`within_cap`] against `rt`'s own cap: the step calls it has left
/// before it refuses the next one.
pub(crate) fn within_runtime_cap(
    finish_line: Option<u64>,
    rt: &cellgov_core::Runtime,
) -> Option<u64> {
    within_cap(
        finish_line,
        rt.max_steps().saturating_sub(rt.steps_taken()) as u64,
    )
}

fn anchor_steps_under(root: &Path, content_id: &str, cell: &CellKey) -> Option<u64> {
    match load_anchor(&boot_anchor_path(root, content_id, cell)) {
        Ok(anchor) => anchor.map(|summary| summary.steps),
        // Direct runs report malformed anchors here because they have no anchor gate.
        Err(e) => {
            crate::boot_log::warn_line(&format!("anchor: {e}; the bar counts with no finish line"));
            None
        }
    }
}

#[cfg(test)]
#[path = "tests/finish_line_tests.rs"]
mod tests;
