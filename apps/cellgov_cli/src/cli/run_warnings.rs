//! The warnings about a CellGov run that a scenario, a comparison and an
//! exploration print beside their report.

use cellgov_boot::first_invariant_break;
use cellgov_core::FirstInvariantBreak;
use cellgov_log::message;

/// Writes the first LV2 host invariant break to stderr so callers can parse the JSON on stdout.
pub(crate) fn report_first_invariant_break(first: Option<&FirstInvariantBreak>) {
    if let Some(first) = first {
        eprintln!("warning: {}", message(&first_invariant_break(first)));
    }
}

/// Report the MFC exception a run raised, which its stall does not name,
/// on stderr beside the invariant-break line.
pub(crate) fn report_first_mfc_exception(line: Option<&str>) {
    if let Some(line) = line {
        eprintln!("warning: SPU_MFC_EXCEPTION: {line}");
    }
}
