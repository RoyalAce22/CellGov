use super::*;

use cellgov_install::manifest::Sha256 as HexSha256;

use crate::cli::store::read::model::{DivergenceDoc, STORE_FORMAT_VERSION};

fn hash(byte: u8) -> HexSha256 {
    HexSha256([byte; 32])
}

fn doc(entries: Vec<VerifiedEntryDoc>) -> VerifyDoc {
    let clean = entries.iter().all(|e| e.divergences.is_empty());
    VerifyDoc {
        format_version: STORE_FORMAT_VERSION,
        store: "vfs".to_string(),
        store_moved: false,
        subject: "TEST00000".to_string(),
        entries,
        clean,
    }
}

#[test]
fn a_clean_pass_reports_what_it_checked() {
    let rendered = render_verify(
        &doc(vec![VerifiedEntryDoc {
            entry: "base".to_string(),
            matched: 42,
            divergences: Vec::new(),
            kernel_omission: None,
            hypervisor_omission: None,
        }]),
        "title TEST00000",
    );
    assert_eq!(
        rendered,
        "title TEST00000: 42 artefact(s) match their record\n"
    );
}

#[test]
fn a_kernel_the_entry_does_not_store_is_named_as_unchecked_not_as_a_divergence() {
    let d = doc(vec![VerifiedEntryDoc {
        entry: "4.93".to_string(),
        matched: 370,
        divergences: Vec::new(),
        kernel_omission: Some("update_files carries no CORE_OS_PACKAGE.pkg".to_string()),
        hypervisor_omission: None,
    }]);
    assert!(d.clean);
    let rendered = render_verify(&d, "firmware 4.93");
    let lines: Vec<&str> = rendered.lines().collect();
    assert_eq!(
        lines,
        [
            "4.93: kernel not checked: update_files carries no CORE_OS_PACKAGE.pkg",
            "firmware 4.93: 370 artefact(s) match their record",
        ]
    );
}

#[test]
fn a_pass_that_examined_no_artefact_is_not_a_clean_verdict() {
    let empty = doc(vec![VerifiedEntryDoc {
        entry: "base".to_string(),
        matched: 0,
        divergences: Vec::new(),
        kernel_omission: None,
        hypervisor_omission: None,
    }]);
    assert!(empty.clean);
    assert!(checked_nothing(&empty));

    assert!(!checked_nothing(&doc(vec![VerifiedEntryDoc {
        entry: "base".to_string(),
        matched: 1,
        divergences: Vec::new(),
        kernel_omission: None,
        hypervisor_omission: None,
    }])));
}

#[test]
fn every_divergence_gets_its_own_line() {
    let rendered = render_verify(
        &doc(vec![VerifiedEntryDoc {
            entry: "base".to_string(),
            matched: 1,
            kernel_omission: None,
            hypervisor_omission: None,
            divergences: vec![
                DivergenceDoc {
                    path: "a/PARAM.SFO".to_string(),
                    kind: "missing".to_string(),
                    expected: None,
                    found: None,
                    reason: None,
                },
                DivergenceDoc {
                    path: "a/EBOOT.BIN".to_string(),
                    kind: "modified".to_string(),
                    expected: Some(hash(0xaa).to_hex()),
                    found: Some(hash(0xbb).to_hex()),
                    reason: None,
                },
            ],
        }]),
        "title TEST00000",
    );
    let lines: Vec<&str> = rendered.lines().collect();
    assert_eq!(
        lines.len(),
        3,
        "one line per divergence plus a total: {rendered}"
    );
    assert_eq!(lines[0], "a/PARAM.SFO: missing");
    assert!(
        lines[1].starts_with("a/EBOOT.BIN: modified (recorded "),
        "{rendered}"
    );
    assert_eq!(lines[2], "title TEST00000: 2 of 3 artefact(s) diverged");
}
