//! An import namespace that no firmware module provides is a warning, and its
//! line stays on the stream of the notes.

use std::cell::RefCell;
use std::collections::BTreeMap;

use cellgov_install::manifest::{
    FirmwareIdentity, FirmwareManifest, Sha256, SUPPORTED_FORMAT_VERSION,
};
use cellgov_mem::GuestMemory;
use cellgov_ppu::prx::ImportedModule;

use super::{load_firmware_set_from, FirmwareCandidates};
use crate::{BootSink, GuestStream, LineLevel};

/// The lines of each stream. A note has the level `Info`.
#[derive(Default)]
struct Streams {
    notes: RefCell<Vec<(LineLevel, String)>>,
    warnings: RefCell<Vec<String>>,
}

impl BootSink for Streams {
    fn note(&self, line: &str) {
        self.note_at(LineLevel::Info, line);
    }
    fn warn(&self, line: &str) {
        self.warnings.borrow_mut().push(line.to_string());
    }
    fn note_at(&self, level: LineLevel, line: &str) {
        self.notes.borrow_mut().push((level, line.to_string()));
    }
    fn guest_text(&self, _stream: GuestStream, _bytes: &[u8]) {}
}

#[test]
fn a_namespace_that_no_module_provides_is_the_one_warning_of_the_load() {
    let candidates = FirmwareCandidates {
        root: "firmware".into(),
        manifest: FirmwareManifest {
            format_version: SUPPORTED_FORMAT_VERSION,
            firmware: FirmwareIdentity {
                image_version: "0x0001000000000000".to_string(),
                version: "1.00".to_string(),
                pup_sha256: Sha256([0; 32]),
            },
            files: Vec::new(),
        },
        modules: BTreeMap::new(),
        internal_paths: Vec::new(),
        include_internal: false,
    };
    let imports = [ImportedModule {
        name: "ownLibrary".to_string(),
        functions: Vec::new(),
        variables: Vec::new(),
    }];
    let sink = Streams::default();
    let mut mem = GuestMemory::new(0x4_0000);
    load_firmware_set_from(&candidates, &imports, &mut mem, 0x1_0000, None, &sink)
        .expect("an empty set loads");
    let on_warnings = sink.warnings.into_inner();
    assert!(on_warnings.is_empty(), "{on_warnings:?}");
    let lines = sink.notes.into_inner();
    let warnings: Vec<&str> = lines
        .iter()
        .filter(|(level, _)| *level == LineLevel::Warn)
        .map(|(_, line)| line.as_str())
        .collect();
    assert_eq!(
        warnings,
        ["prx: title imports namespace \"ownLibrary\": no firmware module provides it"],
        "{lines:?}"
    );
}
