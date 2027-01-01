//! An import namespace that no firmware module provides is a warning, and its
//! line stays on the stream of the notes.

use std::cell::RefCell;
use std::collections::BTreeMap;

use cellgov_diag::{Level, Place, Record};
use cellgov_install::manifest::{
    FirmwareIdentity, FirmwareManifest, Sha256, SUPPORTED_FORMAT_VERSION,
};
use cellgov_log::message;
use cellgov_mem::GuestMemory;
use cellgov_ppu::prx::ImportedModule;

use super::{load_firmware_set_from, FirmwareCandidates};
use crate::{BootSink, GuestStream, Stream};

#[derive(Default)]
struct Records(RefCell<Vec<(Stream, Record)>>);

impl BootSink for Records {
    fn record(&self, stream: Stream, record: &Record) {
        self.0.borrow_mut().push((stream, record.clone()));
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
    let sink = Records::default();
    let mut mem = GuestMemory::new(0x4_0000);
    // A spawned process loads its set in the middle of the run.
    let at = Place::at_step(7);
    load_firmware_set_from(&candidates, &imports, &mut mem, 0x1_0000, None, at, &sink)
        .expect("an empty set loads");
    let records = sink.0.into_inner();
    assert!(records.iter().all(|(_, record)| record.at == at));
    let warnings: Vec<(Stream, String)> = records
        .iter()
        .filter(|(stream, record)| *stream == Stream::Warnings || record.level == Level::Warn)
        .map(|(stream, record)| (*stream, message(&record.event)))
        .collect();
    let unprovided =
        "prx: title imports namespace \"ownLibrary\": no firmware module provides it".to_string();
    assert_eq!(warnings, [(Stream::Notes, unprovided)], "{records:?}");
}
