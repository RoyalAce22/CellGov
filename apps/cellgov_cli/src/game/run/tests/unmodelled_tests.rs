use super::*;
use cellgov_lv2_archive::{CallerRow, GateRow, GateState};
use cellgov_ps3_abi::lv2::census::PupCensusClass;

#[test]
fn the_committed_archives_the_report_reads_all_parse() {
    assert!(parse(&NAME, NAME_TSV).is_ok());
    assert!(parse(&CAPABILITY_GATE, GATE_TSV).is_ok());
    assert!(parse(&CALLER, CALLER_TSV).is_ok());
}

#[test]
fn the_report_carries_every_site_of_a_caller_and_the_warning_only_the_calls() {
    let caller = CallerRow {
        pup_sha256: "ab".repeat(32),
        module: "sys/a.sprx".to_string(),
        ordinal: 9,
        sites: vec![16, 32, 48],
    };
    let gate = GateRow {
        pup_sha256: "ab".repeat(32),
        ordinal: 9,
        state: GateState::Gated,
        reads: Some("a".to_string()),
        fail_errno: Some(0x8001_0009),
    };
    let row = ReportRow::from(UnmodelledSyscall {
        ordinal: 9,
        hits: 2,
        names: Vec::new(),
        census: PupCensusClass::NotExtracted,
        gate: Some(&gate),
        callers: vec![&caller],
    });
    assert_eq!(
        serde_json::to_string(&row).unwrap(),
        concat!(
            r#"{"ordinal":9,"hits":2,"names":[],"census":"not_extracted","#,
            r#""gate":{"state":"gated","reads":"a","fail_errno":2147549193,"fail_errno_name":"CELL_EPERM"},"#,
            r#""caller_evidence":[{"module":"sys/a.sprx","sites":[16,32,48]}]}"#
        )
    );
    let unnamed = |ordinal| {
        ReportRow::from(UnmodelledSyscall {
            ordinal,
            hits: 1,
            names: Vec::new(),
            census: PupCensusClass::NotExtracted,
            gate: None,
            callers: Vec::new(),
        })
    };
    let named = ReportRow {
        names: vec![Name {
            name: "sys_a",
            source: "a",
            reference: None,
        }],
        ..unnamed(12)
    };
    assert_eq!(
        summary_line(&[row, named]),
        "lv2: Not modelled: these system calls: 9, 12 sys_a"
    );
}
