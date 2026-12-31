//! Hides the paths of the host in the documents of the read commands.
//!
//! People paste a document into a report. The report for a terminal keeps
//! the paths as they are.

use std::path::Path;

use crate::boot_log::Mask;

use super::model::{
    FirmwareDoc, FirmwareListDoc, KernelCoverageDoc, PupVerifyDoc, StatusDoc, TitleDoc,
    TitleListDoc, VerifiedEntryDoc, VerifyDoc,
};

/// A text of a document that can name a place on the host.
pub(crate) enum HostText<'a> {
    /// The text is one path.
    Path(&'a mut String),
    /// The text can have paths in it, such as the text of an error.
    Message(&'a mut String),
}

/// A document of a read command.
pub(crate) trait StoreDoc: Clone + serde::Serialize {
    /// Each text of the document that can name a place on the host.
    ///
    /// A path from [`super::model::store_rel`] is not one of them. Its reader
    /// needs it unchanged, and it starts at the store.
    fn host_texts(&mut self) -> Vec<HostText<'_>>;
}

/// `doc` as JSON, with the paths of the host hidden. `store` is the root of
/// the store that `doc` describes.
///
/// # Errors
///
/// Returns an error if `serde_json` refuses the document.
pub(super) fn to_json<T: StoreDoc>(store: &Path, doc: &T) -> serde_json::Result<String> {
    let mask = Mask::of_process(store, &[]);
    let mut doc = doc.clone();
    for text in doc.host_texts() {
        match text {
            HostText::Path(path) => *path = mask.host_path(path),
            HostText::Message(message) => *message = mask.line(message),
        }
    }
    serde_json::to_string_pretty(&doc)
}

fn messages<'a>(texts: impl IntoIterator<Item = &'a mut Option<String>>) -> Vec<HostText<'a>> {
    let texts = texts.into_iter().flatten();
    texts.map(HostText::Message).collect()
}

fn firmware_texts(entries: &mut [FirmwareDoc]) -> impl Iterator<Item = HostText<'_>> {
    entries.iter_mut().flat_map(|entry| {
        let omission = entry.core_os.as_mut().map(|block| &mut block.omission);
        messages(omission.into_iter().chain([&mut entry.manifest_error]))
    })
}

fn title_texts(titles: &mut [TitleDoc]) -> impl Iterator<Item = HostText<'_>> {
    titles.iter_mut().flat_map(|title| {
        let base = title.base.as_mut().map(|base| &mut base.param_sfo_error);
        let updates = title.updates.iter_mut();
        messages(
            base.into_iter()
                .chain(updates.map(|update| &mut update.param_sfo_error)),
        )
    })
}

fn verified_texts(entries: &mut [VerifiedEntryDoc]) -> impl Iterator<Item = HostText<'_>> {
    entries.iter_mut().flat_map(|entry| {
        let omissions = [&mut entry.kernel_omission, &mut entry.hypervisor_omission];
        let reasons = entry.divergences.iter_mut().map(|found| &mut found.reason);
        messages(omissions.into_iter().chain(reasons))
    })
}

impl StoreDoc for StatusDoc {
    fn host_texts(&mut self) -> Vec<HostText<'_>> {
        let store = std::iter::once(HostText::Path(&mut self.store));
        store
            .chain(firmware_texts(&mut self.firmware))
            .chain(title_texts(&mut self.titles))
            .collect()
    }
}

impl StoreDoc for FirmwareListDoc {
    fn host_texts(&mut self) -> Vec<HostText<'_>> {
        let store = std::iter::once(HostText::Path(&mut self.store));
        store.chain(firmware_texts(&mut self.firmware)).collect()
    }
}

impl StoreDoc for TitleListDoc {
    fn host_texts(&mut self) -> Vec<HostText<'_>> {
        let store = std::iter::once(HostText::Path(&mut self.store));
        store.chain(title_texts(&mut self.titles)).collect()
    }
}

impl StoreDoc for VerifyDoc {
    fn host_texts(&mut self) -> Vec<HostText<'_>> {
        let store = std::iter::once(HostText::Path(&mut self.store));
        store.chain(verified_texts(&mut self.entries)).collect()
    }
}

impl StoreDoc for PupVerifyDoc {
    fn host_texts(&mut self) -> Vec<HostText<'_>> {
        let directory = std::iter::once(HostText::Path(&mut self.pup_directory));
        let reasons = self.mismatched.iter_mut().map(|found| &mut found.reason);
        directory
            .chain(messages(reasons))
            .chain(verified_texts(&mut self.installed))
            .collect()
    }
}

impl StoreDoc for KernelCoverageDoc {
    fn host_texts(&mut self) -> Vec<HostText<'_>> {
        let paths = [&mut self.store, &mut self.vault].map(HostText::Path);
        let details = self.entries.iter_mut().map(|entry| &mut entry.detail);
        paths.into_iter().chain(messages(details)).collect()
    }
}

#[cfg(test)]
#[path = "tests/host_text_tests.rs"]
mod tests;
