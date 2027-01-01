//! A census of a boot whose kernel requests program segments: what the report
//! says about the service, and the boots that give no rows.

use super::*;

static UNAVAILABLE: SegmentServiceUnavailable = SegmentServiceUnavailable::DecryptDisabled;

fn refused(reason: SegmentRefusal) -> RefusedSegment {
    RefusedSegment {
        spe: 11,
        segment: 2,
        reason,
    }
}

/// A boot that the hypercall `number` stops.
fn boot(
    number: u64,
    segment_service: Option<[u8; 32]>,
    refused_segments: Vec<RefusedSegment>,
) -> KernelRun {
    KernelRun {
        steps: 10,
        stop: KernelRunStop::Refused(HypercallRefusal::UnmodelledInput {
            number,
            unit: cellgov_event::UnitId::new(0),
            pc: 0x100,
            what: Gap::not_modelled(System::Lv1, "a case"),
        }),
        missing_sectors: None,
        sector_identities: Vec::new(),
        segment_service,
        refused_segments,
        last_opened_program: None,
        last_opened_module: None,
        storage_requests: Vec::new(),
        repository_reads: Vec::new(),
        console: Vec::new(),
        thread0: None,
        thread1: None,
        hypercall_sites: Default::default(),
        progress: Default::default(),
    }
}

#[test]
fn a_boot_whose_reads_depend_on_the_hosts_keys_or_memory_gives_no_rows() {
    let damaged = SegmentRefusal::Damaged { what: "a check" };
    let served = Some([0xAB; 32]);
    let no_key = refused(SegmentRefusal::NoKey);
    let no_memory = refused(SegmentRefusal::NoHostMemory);
    let rows = [
        (
            "another hypercall, no service",
            boot(248, None, vec![]),
            None,
        ),
        (
            "a damaged segment",
            boot(248, served, vec![refused(damaged)]),
            None,
        ),
        (
            "a host with too little memory",
            boot(99, served, vec![refused(damaged), no_memory]),
            Some(format!(
                "this host has too little memory for the kernel's program segments, so the boot of \
                 10 steps and 0 repository reads gives no rows: {no_memory}"
            )),
        ),
        (
            "a missing key",
            boot(248, served, vec![refused(damaged), no_key]),
            Some(format!(
                "the kernel's reads depend on this host's keys, so the boot of 10 steps and 0 \
                 repository reads gives no rows: {no_key}"
            )),
        ),
        (
            "a request, no service",
            boot(99, None, vec![]),
            Some(format!(
                "the boot stopped after 10 steps and 0 repository reads (not modelled: a case), \
                 and this host has no service for program segments: {UNAVAILABLE}"
            )),
        ),
        ("a request, a service", boot(99, served, vec![]), None),
    ];
    for (row, boot, expected) in rows {
        let unavailable = boot.segment_service.is_none().then_some(&UNAVAILABLE);
        let error = check_segments(&boot, unavailable).err();
        assert_eq!(error.map(|error| error.to_string()), expected, "{row}");
    }
}

#[test]
fn a_census_report_names_the_segment_service_or_why_there_is_none_and_each_refusal() {
    let lines = |boot: &KernelRun, unavailable| {
        let args = tests::args("00", "4.93", "archive".into());
        let mut records = report(&args, boot, unavailable);
        records
            .retain(|record| record.line.starts_with("lv1: ") && !record.line.contains("Stopped"));
        // The place of the stop follows the inputs.
        records.pop();
        tests::shown(&records)
    };
    assert_eq!(
        lines(&boot(99, None, vec![]), Some(&UNAVAILABLE)),
        format!("Warn lv1: {UNAVAILABLE}")
    );
    let no_key = refused(SegmentRefusal::NoKey);
    assert_eq!(
        lines(&boot(248, Some([0xAB; 32]), vec![no_key]), None),
        format!(
            "Debug lv1: program segment service {}\nWarn lv1: {no_key}",
            "ab".repeat(32)
        )
    );
}
