//! The lines of a census report: the sector sources of a run, its first
//! process and its work, and the write to stdout.

use cellgov_boot::kernel::{FirstProcess, KernelProgress, KernelWork};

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
    assert_eq!(source_records(&boot), []);
    assert_eq!(
        shown(&progress_records(&boot)),
        "Info boot: no process started\nDebug boot: 10 steps, 0 instructions, 0 guest ticks"
    );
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
            shown(&progress_records(&past_first_process)),
            format!(
                "Debug boot: first process at 0x10230, step 7\n\
                 Debug boot: first process: hardware thread 1{text}, after 20 instructions, 30 \
                 guest ticks\n\
                 Debug boot: 10 steps, 40 instructions, 50 guest ticks"
            )
        );
    }
    let with_sources = KernelRun {
        sector_identities: vec![(3, 1, [0xAB; 32]), (4, 2, [0x01; 32])],
        ..boot
    };
    assert_eq!(
        shown(&source_records(&with_sources)),
        format!(
            "Debug storage: region 1 of device 3: image {}\n\
             Debug storage: region 2 of device 4: image {}",
            "ab".repeat(32),
            "01".repeat(32)
        )
    );

    let mut out = Vec::new();
    let record = Record::new(Level::Info, "a", "line");
    write_record(&mut out, &record).expect("a written line");
    assert_eq!(out, b"a: line\n");
    // An empty slice takes no byte, as a pipe with no reader does.
    let refused = write_record(&mut [][..], &record).expect_err("a refused line");
    assert_eq!(
        refused.to_string(),
        "write stdout: failed to write whole buffer"
    );
}
