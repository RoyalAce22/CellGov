//! The report of a `verify` command, and the status it exits with.
//!
//! A run that finds a divergence exits [`exit_codes::DIVERGED`] and
//! names every artefact that did not match, one per line.

use std::path::Path;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::OutputFormat;

use super::emit;
use super::model::{VerifiedEntryDoc, VerifyDoc};

/// A pass that examined no artefact at all.
///
/// `clean` is the absence of divergence, so a record naming no file
/// makes it vacuously true.
fn checked_nothing(doc: &VerifyDoc) -> bool {
    doc.matched() + doc.diverged() == 0
}

/// Prints the report of `doc` and returns the status of the command.
///
/// # Errors
///
/// Returns an error if the pass examined no artefact, or if the report does
/// not render.
pub(crate) fn finish_verify(
    root: &Path,
    doc: &VerifyDoc,
    format: OutputFormat,
    subject: &str,
) -> Result<CommandExitCode, CommandError> {
    if checked_nothing(doc) {
        return Err(CommandError::failed(format!(
            "{subject}: the install record names no file, so the pass examined nothing; \
             reinstall the entry to write a record that covers its tree"
        )));
    }
    emit(format, root, doc, || {
        print!("{}", render_verify(doc, subject))
    })?;
    Ok(CommandExitCode::new(if doc.clean {
        0
    } else {
        exit_codes::DIVERGED
    }))
}

pub(crate) fn render_verify(doc: &VerifyDoc, subject: &str) -> String {
    let mut out = String::new();
    for entry in &doc.entries {
        out.push_str(&render_entry(entry));
    }
    let checked = doc.matched() + doc.diverged();
    out.push_str(&if doc.clean {
        format!("{subject}: {checked} artefact(s) match their record\n")
    } else {
        format!(
            "{subject}: {} of {checked} artefact(s) diverged\n",
            doc.diverged()
        )
    });
    out
}

/// Render one installed entry with the shared verification vocabulary.
pub(crate) fn render_entry(entry: &VerifiedEntryDoc) -> String {
    let mut out = String::new();
    // An omission is no divergence: the pass found nothing wrong.
    // The line keeps a clean summary from claiming a kernel or a
    // hypervisor the pass did not check.
    if let Some(why) = &entry.kernel_omission {
        out.push_str(&format!("{}: kernel not checked: {why}\n", entry.entry));
    }
    if let Some(why) = &entry.hypervisor_omission {
        out.push_str(&format!("{}: hypervisor not checked: {why}\n", entry.entry));
    }
    for divergence in &entry.divergences {
        out.push_str(
            &match (&divergence.expected, &divergence.found, &divergence.reason) {
                (Some(expected), Some(found), _) => format!(
                    "{}: modified (recorded {expected}, found {found})\n",
                    divergence.path
                ),
                (_, _, Some(reason)) => {
                    format!("{}: no module image ({reason})\n", divergence.path)
                }
                _ => format!("{}: missing\n", divergence.path),
            },
        );
    }
    out
}

#[cfg(test)]
#[path = "tests/verify_tests.rs"]
mod tests;
