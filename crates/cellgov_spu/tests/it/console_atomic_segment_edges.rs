//! A getllar on a line of the PPU data segment and one on a line of the
//! uninitialized data, as the `spu_mfc_segment_edges` capture shows
//! them, run through the runtime.
//!
//! The console refuses the first with the data-segment cause, MFC_DAR at
//! the line, because the segment carries no SPU flag. The second
//! completes, because the uninitialized data carries both SPU flags.

use cellgov_core::Runtime;
use cellgov_exec::YieldReason;
use cellgov_lv2::GroupState;
use cellgov_mem::{GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu::{MFC_CMD, MFC_EAL, MFC_GETLLAR, MFC_LSA, MFC_RD_ATOMIC_STAT};
use cellgov_ps3_abi::lv2::spu::{event, group_join_cause};
use cellgov_time::Budget;

use crate::asm::{rdch, stop, wrch};
use crate::support::loaded_spu;

/// The probe whose capture this file replays.
const PROBE: &str = "spu_mfc_segment_edges";

/// The bytes before the case records, and each record's length.
const HEADER: usize = 80;
const RECORD: usize = 72;

/// The case count of the capture.
const CASES: usize = 8;

/// The report marker of a command that completed.
const EXIT_DONE: u32 = 0x600D;

/// The local-store line the command names.
const LS_LINE: u32 = 0x400;

/// The exception queue the tests connect.
const QUEUE: u32 = 0x8500_0001;

/// One case's answers on the console.
struct Case {
    /// The receive's answer: 0 when the event came.
    received: u32,
    /// The event's cause.
    cause: u32,
    /// MFC_DAR.
    dar: u64,
    /// How the group's join ended.
    join_cause: u32,
    /// The SPU's report marker.
    marker: u32,
    /// The line's address.
    target: u64,
}

/// The cases of the capture.
fn console() -> Vec<Case> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(4), 0, "the queue destroy succeeded");
    assert_eq!(word(8) as usize, CASES);
    assert_eq!(p.len(), HEADER + RECORD * CASES);
    (0..CASES)
        .map(|k| {
            let at = HEADER + RECORD * k;
            Case {
                received: word(at),
                cause: word(at + 12),
                dar: u64::from(word(at + 16)) << 32 | u64::from(word(at + 20)),
                join_cause: word(at + 32),
                marker: word(at + 48),
                target: u64::from(word(at + 68)),
            }
        })
        .collect()
}

/// What one getllar did in CellGov.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The events the exception queue holds: cause and MFC_DAR.
    events: Vec<(u32, u64)>,
    /// Whether the runtime kept an MFC exception for the host.
    kept: bool,
    /// Whether the SPU ran past the command to its stop.
    finished: bool,
}

/// Runs a getllar of the line at `ea` from the only thread of a group
/// whose exception event goes to [`QUEUE`]. Memory holds the 64 KiB page
/// of the line, which the MFC does not translate when `unmapped` is set.
fn run(ea: u64, unmapped: bool) -> Outcome {
    let page = ea & !0xFFFF;
    let mut memory =
        GuestMemory::from_regions(vec![Region::new(page, 0x1_0000, "main", PageSize::Page64K)])
            .expect("one region");
    if unmapped {
        memory.declare_mfc_unmapped(page, 0x1_0000);
    }
    let mut rt = Runtime::new(memory, Budget::new(200), 800);
    let program = [
        wrch(MFC_LSA, 10),
        wrch(MFC_EAL, 12),
        wrch(MFC_CMD, 20),
        rdch(31, MFC_RD_ATOMIC_STAT),
        stop(0),
    ];
    let regs = [(10, LS_LINE), (12, ea as u32), (20, MFC_GETLLAR)];
    let unit = rt.register_unit_with(|id| loaded_spu(id, &program, &regs));
    let host = rt.lv2_host_mut();
    assert!(host.event_queues_mut().create_with_id(QUEUE, 8));
    let groups = host.thread_groups_mut();
    let group = groups.create(1).expect("a group id");
    groups.get_mut(group).expect("the group").state = GroupState::Running;
    groups.record_spu(unit, group, 0).expect("slot 0");
    assert!(groups.set_group_event_queue(group, event::GROUP_EXCEPTION, Some(QUEUE)));
    let mut finished = false;
    for _ in 0..200 {
        let Ok(mut step) = rt.step() else { break };
        finished |= step.result.yield_reason == YieldReason::Finished;
        if rt.commit_step(&mut step).is_err() {
            break;
        }
    }
    let events = rt
        .lv2_host()
        .event_queues()
        .lookup(QUEUE)
        .expect("the queue")
        .iter()
        .map(|e| ((e.data2 & 0xFFFF_FFFF) as u32, e.data3))
        .collect();
    Outcome {
        events,
        kept: rt.take_mfc_exception().is_some(),
        finished,
    }
}

/// [CBEA p:120 s:9.1.7] a segment fault raises the MFC data-segment interrupt.
#[test]
fn a_getllar_answers_as_on_the_console_but_on_a_line_of_the_ppu_data_segment() {
    let cases = console();
    let segment = Some(event::EXCEPTION_MFC_SEGMENT);
    // (case, the console's cause, or None when the command completed,
    // CellGov's cause, or None when the command completes, whether the
    // loader records the line's page as MFC-unmapped). Sorted by case.
    let rows = [(4, segment, None, true), (5, None, None, false)];
    for (k, console_cause, cellgov_cause, unmapped) in rows {
        let case = &cases[k];
        match console_cause {
            Some(cause) => {
                assert_eq!(case.received, 0, "case {k}: the event came");
                assert_eq!(case.cause, cause, "case {k}");
                assert_eq!(case.dar, case.target, "case {k}: MFC_DAR");
                assert_eq!(case.join_cause, group_join_cause::TERMINATED, "case {k}");
                assert_eq!(case.marker, 0, "case {k}: the SPU stopped at the command");
            }
            None => {
                assert_ne!(case.received, 0, "case {k}: no event");
                assert_eq!(
                    case.join_cause,
                    group_join_cause::ALL_THREADS_EXIT,
                    "case {k}"
                );
                assert_eq!(case.marker, EXIT_DONE, "case {k}: the command completed");
            }
        }
        // The lock-line commands do not read the MFC-unmapped spans, so
        // CellGov completes the getllar on the PPU data segment.
        let want = Outcome {
            events: cellgov_cause
                .map(|c| (c, case.target))
                .into_iter()
                .collect(),
            kept: false,
            finished: cellgov_cause.is_none(),
        };
        assert_eq!(
            run(case.target, unmapped),
            want,
            "case {k}: the known defect changed: CellGov's answer now differs \
             from {cellgov_cause:?}; assert the console's"
        );
    }
}
