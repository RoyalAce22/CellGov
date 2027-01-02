use cellgov_diag::System;
use cellgov_event::UnitId;
use cellgov_lv1::SectorSourceError;

use super::*;

const CASE: Gap = Gap::not_modelled(System::Lv1, "a case");
static UNAVAILABLE: SegmentServiceUnavailable = SegmentServiceUnavailable::DecryptDisabled;

fn refused(reason: SegmentRefusal) -> RefusedSegment {
    RefusedSegment {
        spe: 11,
        segment: 2,
        reason,
    }
}

fn stopped_by_call(number: u64) -> KernelRun {
    run(KernelRunStop::Refused(HypercallRefusal::UnmodelledInput {
        number,
        unit: UnitId::new(0),
        pc: 0x100,
        what: CASE,
    }))
}

fn run(stop: KernelRunStop) -> KernelRun {
    KernelRun {
        steps: 10,
        stop,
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
    }
}

#[test]
fn a_run_depends_on_the_keys_the_memory_the_files_and_the_step_cap_of_its_host_only() {
    let damaged = refused(SegmentRefusal::Damaged { what: "a check" });
    let unsupported = refused(SegmentRefusal::Unsupported { what: "a form" });
    let no_key = refused(SegmentRefusal::NoKey);
    let no_memory = refused(SegmentRefusal::NoHostMemory);
    let with_refusals = |number, refused_segments| KernelRun {
        refused_segments,
        ..stopped_by_call(number)
    };
    let with_missing = |missing| KernelRun {
        missing_sectors: Some(missing),
        ..stopped_by_call(248)
    };
    let (device, region) = (4, 2);
    let source = MissingSectors::Source {
        device,
        region,
        source: SectorSourceError::Changed {
            name: "d/file".to_string(),
        },
    };
    let request = stopped_by_call(AUTHENTICATE_PROGRAM_SEGMENT);
    for (row, run, no_segments, expected) in [
        ("another call", stopped_by_call(248), None, None),
        (
            "another call, no service",
            stopped_by_call(248),
            Some(&UNAVAILABLE),
            None,
        ),
        (
            "a damaged segment",
            with_refusals(248, vec![damaged]),
            None,
            None,
        ),
        (
            "an unsupported request",
            with_refusals(248, vec![unsupported]),
            None,
            None,
        ),
        (
            "a missing key",
            with_refusals(248, vec![damaged, no_key]),
            None,
            Some(HostDependence::SegmentKey(no_key)),
        ),
        (
            "too little memory",
            with_refusals(99, vec![damaged, no_memory]),
            None,
            Some(HostDependence::SegmentHostMemory(no_memory)),
        ),
        (
            "a missing key before a step cap",
            KernelRun {
                refused_segments: vec![no_key],
                ..run(KernelRunStop::StepCap)
            },
            None,
            Some(HostDependence::SegmentKey(no_key)),
        ),
        (
            "a request, a service",
            KernelRun {
                segment_service: Some([0xAB; 32]),
                ..request.clone()
            },
            None,
            None,
        ),
        (
            "a request, no service",
            request,
            Some(&UNAVAILABLE),
            Some(HostDependence::NoSegmentService {
                what: CASE,
                unavailable: UNAVAILABLE.clone(),
            }),
        ),
        (
            "a step cap",
            run(KernelRunStop::StepCap),
            None,
            Some(HostDependence::StepCap),
        ),
        (
            "a source with no bytes",
            with_missing(source.clone()),
            None,
            Some(HostDependence::SectorSource(Box::new(source))),
        ),
        (
            "no source",
            with_missing(MissingSectors::NoSource { device, region }),
            None,
            None,
        ),
        (
            "a clear flag",
            with_missing(MissingSectors::FlagClear { device, region }),
            None,
            None,
        ),
        (
            "a set flag",
            with_missing(MissingSectors::FlagSet { device, region }),
            None,
            None,
        ),
    ] {
        assert_eq!(run.host_dependence(no_segments), expected, "{row}");
    }
}
