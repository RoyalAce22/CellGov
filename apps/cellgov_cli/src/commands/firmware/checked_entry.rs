//! The check of one installed entry, for `firmware verify` and
//! `firmware verify-pups`.

use cellgov_install::firmware_verify::{verify_firmware_entry, ModuleDivergence, ModuleFault};
use cellgov_install::keys::KeyVault;
use cellgov_install::store::inventory::FirmwareEntry;
use cellgov_install::store::KernelAbsence;

use crate::cli::exit::CommandError;
use crate::cli::store::read::model::{
    DivergenceDoc, VerifiedEntryDoc, HYPERVISOR_NOT_RECORDED, KERNEL_NOT_RECORDED,
};
use crate::cli::store::read::StoreView;

/// Verify one installed firmware entry: its modules and its stored CoreOS SELFs.
pub(super) fn firmware_entry_doc(
    view: &StoreView,
    entry: &FirmwareEntry,
    keys: &KeyVault,
) -> Result<VerifiedEntryDoc, CommandError> {
    let version = &entry.version;
    // An empty manifest refuses as `EmptyManifest`, so an entry that
    // verifies has examined at least one module.
    let checked = verify_firmware_entry(&entry.entry_dir, entry.core_os.as_ref(), keys)
        .map_err(|error| CommandError::failed(format!("firmware verify {version}: {error}")))?;
    Ok(VerifiedEntryDoc {
        entry: version.to_string(),
        matched: checked.report.matched,
        divergences: checked
            .report
            .divergences
            .iter()
            .map(|f| module_fault_doc(view, f))
            .collect(),
        kernel_omission: checked
            .kernel_absence
            .map(|absence| omission_text(absence, KERNEL_NOT_RECORDED)),
        hypervisor_omission: checked
            .hypervisor_absence
            .map(|absence| omission_text(absence, HYPERVISOR_NOT_RECORDED)),
    })
}

/// Why the pass checked no stored CoreOS SELF, as the report prints it.
///
/// `not_recorded` is the text for a record that predates the
/// `[core_os]` block.
fn omission_text(absence: KernelAbsence<'_>, not_recorded: &str) -> String {
    match absence {
        KernelAbsence::NotRecorded => not_recorded.to_string(),
        KernelAbsence::Omitted(reason) => reason.unwrap_or("not unpacked").to_string(),
    }
}

fn module_fault_doc(view: &StoreView, f: &ModuleFault) -> DivergenceDoc {
    match &f.kind {
        ModuleDivergence::Missing => DivergenceDoc {
            path: view.rel(&f.path),
            kind: "missing".to_string(),
            expected: None,
            found: None,
            reason: None,
        },
        ModuleDivergence::Modified { expected, found } => DivergenceDoc {
            path: view.rel(&f.path),
            kind: "modified".to_string(),
            expected: Some(expected.to_hex()),
            found: Some(found.to_hex()),
            reason: None,
        },
        ModuleDivergence::NoImage { reason } => DivergenceDoc {
            path: view.rel(&f.path),
            kind: "no-image".to_string(),
            expected: None,
            found: None,
            reason: Some(reason.clone()),
        },
    }
}

#[cfg(test)]
#[path = "tests/checked_entry_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/verify_hypervisor_omission_tests.rs"]
mod hypervisor_omission_tests;
