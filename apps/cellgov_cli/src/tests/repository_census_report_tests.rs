//! The lines of a census report: the sector sources of a run, its first
//! process and its work, and the write to stdout.

use cellgov_boot::kernel::{FirstProcess, KernelProgress};

use super::*;

#[test]
fn a_census_report_names_each_sector_source_and_the_first_process_and_refuses_a_closed_stdout() {
    let boot = KernelRun {
        steps: 10,
        stop: KernelRunStop::StepCap,
        missing_sectors: None,
        sector_identities: Vec::new(),
        segment_service: None,
        refused_segments: Vec::new(),
        last_opened_program: None,
        last_opened_module: None,
        storage_requests: Vec::new(),
        repository_reads: Vec::new(),
        console: Vec::new(),
        thread0: None,
        thread1: None,
        hypercall_sites: Default::default(),
        progress: Default::default(),
    };
    assert_eq!(sources_text(&boot), "no storage region has a sector source");
    let work = |instructions, ticks| KernelWork {
        instructions,
        ticks: cellgov_time::GuestTicks::new(ticks),
    };
    for (from, text) in [(Some(0x120), " from pc 0x0000000000000120"), (None, "")] {
        let past_first_process = KernelRun {
            progress: KernelProgress {
                first_process: Some(FirstProcess {
                    thread: 1,
                    from,
                    entry: 0x1_0230,
                    step: 7,
                    work: work(20, 30),
                }),
                at_stop: work(40, 50),
            },
            ..boot.clone()
        };
        assert_eq!(
            progress_text(&past_first_process),
            format!(
                "hardware thread 1 entered the first process at 0x10230{text} in step 7, after \
                 20 instructions and 30 guest ticks; the boot ran 40 instructions and 50 guest \
                 ticks in 10 steps"
            )
        );
    }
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
