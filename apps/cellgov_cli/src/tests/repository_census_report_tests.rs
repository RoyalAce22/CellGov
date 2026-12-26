//! The lines of a census report: the sector sources of a run, and the write to
//! stdout.

use super::*;

#[test]
fn a_census_report_names_each_sector_source_and_refuses_a_closed_stdout() {
    let boot = KernelRun {
        steps: 10,
        stop: KernelRunStop::StepCap,
        missing_sectors: None,
        sector_identities: Vec::new(),
        segment_service: None,
        refused_segments: Vec::new(),
        repository_reads: Vec::new(),
        console: Vec::new(),
        thread0: None,
        thread1: None,
        hypercall_sites: Default::default(),
    };
    assert_eq!(sources_text(&boot), "no storage region has a sector source");
    let with_sources = KernelRun {
        sector_identities: vec![(3, 1, [0xAB; 32]), (4, 2, [0x01; 32])],
        ..boot
    };
    assert_eq!(
        sources_text(&with_sources),
        format!(
            "region 1 of storage device 3 has the sector source {}; \
             region 2 of storage device 4 has the sector source {}",
            "ab".repeat(32),
            "01".repeat(32)
        )
    );

    let mut out = Vec::new();
    write_line(&mut out, "a line").expect("a written line");
    assert_eq!(out, b"repository-census: a line\n");
    // An empty slice takes no byte, as a pipe with no reader does.
    let refused = write_line(&mut [][..], "a line").expect_err("a refused line");
    assert_eq!(
        refused.to_string(),
        "write stdout: failed to write whole buffer"
    );
}
