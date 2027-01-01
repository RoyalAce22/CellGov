//! The texts of a firmware load that name what a number counts or what a
//! digest covers.

use std::cell::RefCell;

use cellgov_diag::Record;
use cellgov_log::message;
use cellgov_ppu::prx::{ImportedFunction, ImportedModule, ImportedVariable};

use super::*;
use crate::GuestStream;

#[derive(Default)]
struct Messages(RefCell<Vec<String>>);

impl BootSink for Messages {
    fn record(&self, _stream: Stream, record: &Record) {
        self.0.borrow_mut().push(message(&record.event));
    }
    fn guest_text(&self, _stream: GuestStream, _bytes: &[u8]) {}
}

#[test]
fn a_load_with_no_firmware_counts_function_and_variable_imports_apart() {
    let function = |nid, stub_addr| ImportedFunction { nid, stub_addr };
    let imports = [ImportedModule {
        name: "ownLibrary".to_string(),
        functions: vec![function(1, 0x100), function(2, 0x104)],
        variables: vec![ImportedVariable {
            vnid: 3,
            vref_addr: 0x108,
        }],
    }];
    let sink = Messages::default();
    let mut mem = GuestMemory::new(0x4_0000);
    install_unresolved_trampolines_only(&imports, &mut mem, 0x2_0000, Place::START, &sink)
        .expect("the trampolines fit");
    assert_eq!(
        sink.0.into_inner(),
        [
            "prx: 1 variable imports unbound",
            "prx: 2 function imports unbound, trampolines 0x00020000..0x00020040",
        ]
    );
}

#[test]
fn a_digest_mismatch_says_that_the_digest_is_of_the_decrypted_module() {
    let error = FirmwareLoadError::ModuleDigestMismatch {
        file: "a.sprx".into(),
        expected: "11".to_string(),
        actual: "22".to_string(),
    };
    assert_eq!(
        error.to_string(),
        "prx: a.sprx: decrypted SHA-256 22, firmware.toml has 11"
    );
}
