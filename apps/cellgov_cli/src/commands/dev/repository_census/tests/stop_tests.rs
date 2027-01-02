use super::tests::{boot_stopped_by, shown, stop_text};
use super::*;
use crate::cli::exit::CommandExitCode;
use cellgov_boot::kernel::KernelPosition;
use cellgov_boot::kernel::KernelRunStop;
use cellgov_effects::FaultKind;
use cellgov_lv1::HypercallRefusal;
use cellgov_lv1::{PausedThread, SectorSourceError};
use cellgov_ppu::exec::PpuFault;

#[path = "command_stop_tests.rs"]
mod command;
#[path = "report_tests.rs"]
mod report;

#[test]
fn a_pause_of_every_thread_names_each_thread_and_its_decrementer_wake() {
    let stop = KernelRunStop::NoWake {
        paused: vec![
            PausedThread {
                thread: 0,
                decrementer_wakes: false,
                decrementer_expiry: None,
            },
            PausedThread {
                thread: 1,
                decrementer_wakes: true,
                decrementer_expiry: None,
            },
        ],
    };
    assert_eq!(
        stop_text(&stop),
        "Fatal boot: Stopped: each hardware thread is paused, and CellGov delivers no wake\n\
         Debug boot: hardware thread 0: no decrementer wake\n\
         Debug boot: hardware thread 1: its decrementer wakes it"
    );
}

#[test]
fn an_unsourced_byte_stop_names_its_addresses_and_the_call_that_left_it() {
    let origin = cellgov_mem::UnsourcedOrigin {
        hypercall: 67,
        what: "a copy of MFC_DAR",
    };
    for (pc, at) in [(Some(0x40), " at pc 0x0000000000000040"), (None, "")] {
        let stop = KernelRunStop::Unsourced {
            thread: 1,
            pc,
            ea: 0x8000_0000_E000_7620,
            real: 0x123_4620,
            origin,
        };
        assert_eq!(
            stop_text(&stop),
            format!(
                "Fatal memory: Stopped: not modelled: the value of a byte that a hypercall left \
                 in memory\n\
                 Debug memory: hardware thread 1{at}, real address 0x1234620, EA \
                 0x80000000e0007620: get_spe_interrupt_status (67) left a copy of MFC_DAR"
            )
        );
    }

    let queued = KernelRunStop::SpuMfc(cellgov_core::RefusedSpuMfc {
        spu: 3,
        stop: cellgov_core::SpuMfcStop::UnsourcedMainStorage { real: 0x10, origin },
    });
    let text = stop_text(&queued);
    let call = ": get_spe_interrupt_status (67) left a copy of MFC_DAR";
    assert!(text.ends_with(call), "{text}");
}

#[test]
fn a_fault_names_the_hardware_thread_or_the_unit_that_faulted() {
    let fault = FaultKind::Guest(0x0000_0007);
    let at = KernelRunStop::Fault {
        thread: 1,
        fault,
        unmodelled_state: None,
        pc: Some(0x110),
    };
    assert_eq!(
        stop_text(&at),
        format!("Fatal ppu: Stopped: a fault of hardware thread 1 at pc 0x0000000000000110\nDebug ppu: {fault:?}")
    );
    let nowhere = KernelRunStop::Fault {
        thread: 0,
        fault,
        unmodelled_state: None,
        pc: None,
    };
    assert_eq!(
        stop_text(&nowhere),
        format!("Fatal ppu: Stopped: a fault of hardware thread 0\nDebug ppu: {fault:?}")
    );
    let unit = cellgov_event::UnitId::new(5);
    for (pc, at) in [(Some(0x40), " at pc 0x0000000000000040"), (None, "")] {
        assert_eq!(
            stop_text(&KernelRunStop::UnitFault { unit, fault, pc }),
            format!("Fatal boot: Stopped: a fault of unit 5{at}, which is no hardware thread\nDebug boot: {fault:?}")
        );
    }

    // A fault at a gap has the gap as its reason.
    let storage = FaultKind::Guest(cellgov_ppu::FAULT_UNMODELLED_STORAGE);
    let name = "an mtmsr that changes MSR[SE]";
    let state = FaultKind::Guest(PpuFault::Unmodelled(name).guest_code());
    let rows = [
        (
            (storage, None),
            ("memory", "the storage at a real address"),
            format!("{storage:?}"),
        ),
        (
            (state, Some(name)),
            ("ppu", name),
            format!("{state:?}: {name}"),
        ),
    ];
    for ((fault, unmodelled_state), (source, thing), code) in rows {
        let at_gap = KernelRunStop::Fault {
            thread: 1,
            fault,
            unmodelled_state,
            pc: Some(0x110),
        };
        assert_eq!(
            stop_text(&at_gap),
            format!(
                "Fatal {source}: Stopped: not modelled: {thing}\n\
                 Debug {source}: a fault of hardware thread 1 at pc 0x0000000000000110\n\
                 Debug {source}: {code}"
            )
        );
    }
}

#[test]
fn a_partition_shutdown_is_a_planned_stop_with_no_gap() {
    let stop = KernelRunStop::Refused(HypercallRefusal::PartitionShutdown {
        unit: cellgov_event::UnitId::new(1),
        pc: 0x40,
        command: 0x100,
    });
    assert_eq!(
        stop_text(&stop),
        "Info lv1: Stopped: the partition ends, with command 0x100\n\
         Debug lv1: shutdown_logical_partition (44) from UnitId(1) at pc 0x0000000000000040"
    );
    // The stop itself has the last calls of the run, and its place has none.
    let records = stop_records(&boot_stopped_by(stop), 100);
    let ends: Vec<bool> = records.iter().map(|record| record.is_end).collect();
    assert_eq!(ends, [true, false]);
}

#[test]
fn a_refused_storage_read_names_its_region_and_ends_a_census_only_without_a_source() {
    let (device, region) = (4, 2);
    let boot = KernelRun {
        steps: 10,
        stop: KernelRunStop::Refused(HypercallRefusal::UnmodelledInput {
            number: 245,
            unit: cellgov_event::UnitId::new(1),
            pc: 0x8000_0000_000a_acc4,
            what: Gap::not_modelled(System::Lv1, "the completion of a storage_read"),
        }),
        missing_sectors: Some(MissingSectors::NoSource { device, region }),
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
    let place = "storage_read (245) from UnitId(1) at pc 0x80000000000aacc4";
    // The regions of the volumes that the options of the command give.
    let rows = [
        ((3, 1), "not provided: /dev_hdd0 (needs: --dev-hdd0)"),
        ((3, 2), "not provided: /dev_hdd1 (needs: --dev-hdd0)"),
        ((3, 9), "not modelled: a storage region"),
        ((4, 2), "not provided: /dev_flash (needs: --dev-flash)"),
        (
            (4, 3),
            "not provided: /dev_flash2 (needs: --empty-dev-flash2)",
        ),
        ((4, 4), "not provided: /dev_flash3 (needs: --dev-flash3)"),
    ];
    for ((device, region), text) in rows {
        let boot = KernelRun {
            missing_sectors: Some(MissingSectors::NoSource { device, region }),
            ..boot.clone()
        };
        assert_eq!(
            shown(&stop_records(&boot, 10)),
            format!(
                "Fatal storage: Stopped: {text}\n\
                 Debug storage: {place}\n\
                 Debug storage: the image of region {region} of storage device {device}"
            )
        );
    }
    assert_eq!(
        census_rows("00", 10, &boot, None).expect("a census end"),
        vec![]
    );

    // The commit of a step that faults can also complete the read.
    let fault = FaultKind::Guest(0x0000_0007);
    let faulted = KernelRun {
        stop: KernelRunStop::Fault {
            thread: 1,
            fault,
            unmodelled_state: None,
            pc: Some(0x110),
        },
        ..boot.clone()
    };
    assert_eq!(
        shown(&stop_records(&faulted, 10)),
        format!(
            "Fatal ppu: Stopped: a fault of hardware thread 1 at pc 0x0000000000000110\n\
             Debug ppu: {fault:?}\n\
             Warn storage: Not provided: /dev_flash (needs: --dev-flash)\n\
             Debug storage: the image of region 2 of storage device 4"
        )
    );

    let name = "d/file".to_string();
    let reason = "denied".to_string();
    let rows = [
        (
            SectorSourceError::Changed { name: name.clone() },
            "d/file changed after CellGov listed it",
        ),
        (
            SectorSourceError::Unreadable { name, reason },
            "d/file cannot be read: denied",
        ),
    ];
    for (source, text) in rows {
        let failed = KernelRun {
            missing_sectors: Some(MissingSectors::Source {
                device,
                region,
                source,
            }),
            repository_reads: vec![cellgov_lv1::RepositoryRead {
                key: cellgov_ps3_abi::lv1::repository::RepositoryKey {
                    lpar: 2,
                    n1: 0,
                    n2: 0,
                    n3: 0,
                    n4: 0,
                },
                values: None,
                basis: cellgov_lv1::ReadBasis::Node,
                unit: cellgov_event::UnitId::new(1),
                pc: 0,
                lr: 0,
                registered: 0,
            }],
            ..boot.clone()
        };
        // The message counts the run's own 10 steps under a cap of 100.
        let error = census_rows("00", 100, &failed, None).expect_err(text);
        assert_eq!(
            error.to_string(),
            format!("no rows, 10 steps, 1 reads: region 2 of storage device 4: {text}")
        );
        assert_eq!(
            shown(&stop_records(&failed, 100)),
            format!(
                "Fatal storage: Stopped: region 2 of storage device 4: {text}\n\
                 Debug storage: {place}"
            )
        );
    }

    // A read with no flag bit 2 has no bytes to give, and the census ends there.
    let clear = KernelRun {
        missing_sectors: Some(MissingSectors::FlagClear { device, region }),
        ..boot.clone()
    };
    assert_eq!(
        census_rows("00", 10, &clear, None).expect("a census end"),
        vec![]
    );
    let text = shown(&stop_records(&clear, 10));
    let line = "Fatal storage: Stopped: not modelled: a storage transfer, when flag bit 2 is clear";
    assert_eq!(text.lines().next(), Some(line));

    let unnamed = KernelRun {
        missing_sectors: None,
        ..boot
    };
    assert_eq!(
        shown(&stop_records(&unnamed, 10)),
        format!(
            "Fatal lv1: Stopped: not modelled: the completion of a storage_read\nDebug lv1: {place}"
        )
    );
}

fn parked_at(pc: u64) -> KernelPosition {
    KernelPosition {
        pc,
        msr: 0,
        status: None,
        last_hypercall: None,
        last_system_call: None,
        last_problem_pc: None,
        recent_pcs: Vec::new(),
    }
}

#[test]
fn a_refused_commit_is_fatal_and_a_step_cap_is_not_and_its_error_names_the_option() {
    assert_eq!(
        stop_text(&KernelRunStop::StepCap),
        "Info boot: Stopped: the step cap of 100"
    );
    let refused = KernelRunStop::Commit {
        unit: cellgov_event::UnitId::new(5),
        pc: Some(0x40),
        error: cellgov_core::CommitError::OutOfRange { effect_index: 0 },
    };
    assert_eq!(
        stop_text(&refused),
        "Fatal boot: Stopped: a commit refusal: effect[0]: write target escapes \
         regions\n\
         Debug boot: unit 5 at pc 0x0000000000000040"
    );
    let error = CommandError::from(RepositoryCensusError::StepCap {
        max_steps: 10,
        steps: 9,
        reads: 1,
    });
    assert_eq!(
        error.to_string(),
        "repository-census: no rows, 9 steps, 1 reads: --max-steps 10 reached"
    );
    assert_eq!(error.level(), Level::Info);
    let failed = CommandExitCode::new(crate::cli::exit_codes::FAILED);
    assert_eq!(error.code(), Some(failed));
    let refused = CommandError::from(RepositoryCensusError::Stdout {
        source: std::io::ErrorKind::BrokenPipe.into(),
    });
    assert_eq!(refused.level(), Level::Fatal);
    assert_eq!(refused.code(), Some(failed));
}

#[test]
fn a_pause_that_no_wake_ends_is_a_census_end_that_keeps_its_reads() {
    let key = cellgov_ps3_abi::lv1::repository::RepositoryKey {
        lpar: 2,
        n1: 0x6269_0000,
        n2: 0x7267_6e74_6f74_616c,
        n3: 0,
        n4: 0,
    };
    let boot = KernelRun {
        steps: 10,
        stop: KernelRunStop::NoWake {
            paused: vec![PausedThread {
                thread: 0,
                decrementer_wakes: true,
                decrementer_expiry: None,
            }],
        },
        missing_sectors: None,
        sector_identities: Vec::new(),
        segment_service: None,
        refused_segments: Vec::new(),
        last_opened_program: None,
        last_opened_module: None,
        storage_requests: Vec::new(),
        repository_reads: vec![cellgov_lv1::RepositoryRead {
            key,
            values: Some((1, 0)),
            basis: cellgov_lv1::ReadBasis::Node,
            unit: cellgov_event::UnitId::new(1),
            pc: 0x8000_0000_0000_ce3c,
            lr: 0x8000_0000_0000_c94c,
            registered: 0b110,
        }],
        console: Vec::new(),
        thread0: Some(parked_at(0x100)),
        thread1: Some(parked_at(0x200)),
        hypercall_sites: Default::default(),
        progress: Default::default(),
    };
    assert_eq!(
        census_rows("00", 10, &boot, None).expect("a pause is where CellGov stops the boot"),
        vec![RepositoryReadRow {
            pup_sha256: "00".to_string(),
            key,
            node: key.path(),
            first: 0,
            pc: 0x8000_0000_0000_ce3c,
            lr: 0x8000_0000_0000_c94c,
            registered: 0b110,
            basis: cellgov_lv1::ReadBasis::Node,
            values: Some((1, 0)),
        }]
    );
}
