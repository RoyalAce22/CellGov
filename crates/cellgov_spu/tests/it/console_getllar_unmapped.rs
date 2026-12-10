//! A getllar on a page that the program does not map, in the effective
//! segment of its SPU segments, as the `spu_mfc_getllar_unmapped`
//! capture shows it, beside a get on the same page.
//!
//! The console refuses each with the data-storage cause. MFC_DAR names
//! the line for a getllar and the first byte for a get.

use cellgov_core::Runtime;
use cellgov_dma::MfcCommandError;
use cellgov_exec::YieldReason;
use cellgov_lv2::GroupState;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu::{MFC_CMD, MFC_EAL, MFC_GETLLAR, MFC_LSA, MFC_RD_ATOMIC_STAT};
use cellgov_ps3_abi::lv2::spu::{event, group_join_cause};
use cellgov_time::Budget;

use crate::asm::{rdch, stop, wrch};
use crate::support::loaded_spu;

/// The probe whose capture this file replays.
const PROBE: &str = "spu_mfc_getllar_unmapped";

/// The bytes before the case records, and each record's length.
const HEADER: usize = 80;
const RECORD: usize = 72;

/// The case count of the capture.
const CASES: usize = 6;

/// The report marker of a command that completed.
const EXIT_DONE: u32 = 0x600D;

/// The local-store line the command names.
const LS_LINE: u32 = 0x400;

/// The exception queue the test connects.
const QUEUE: u32 = 0x8500_0001;

/// The PPU program's 64 KiB pages, which carry no SPU flag.
const PPU_PAGES: (u64, u64) = (0x1_0000, 0x2_0000);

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
    /// The address the command names.
    target: u64,
}

/// The capture: each SPU segment's address and size, then the cases.
fn console() -> ([(u64, u64); 2], Vec<Case>) {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(4), 0, "the queue destroy succeeded");
    assert_eq!(word(8) as usize, CASES);
    assert_eq!(p.len(), HEADER + RECORD * CASES);
    // Program headers 2 and 3: the read-only and the uninitialized data.
    let segment = |h: usize| (u64::from(word(20 + 16 * h)), u64::from(word(24 + 16 * h)));
    let cases = (0..CASES)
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
        .collect();
    ([segment(2), segment(3)], cases)
}

/// Memory as the loader leaves it: the PPU pages, which the MFC does not
/// translate, and the SPU segments in whole 64 KiB pages.
fn memory(spu_segments: [(u64, u64); 2]) -> GuestMemory {
    let page = |(base, size): (u64, u64)| {
        let len = (size + 0xFFFF) & !0xFFFF;
        Region::new(base, len as usize, "segment", PageSize::Page64K)
    };
    let (ppu_base, ppu_len) = PPU_PAGES;
    let mut memory = GuestMemory::from_regions(vec![
        Region::new(ppu_base, ppu_len as usize, "ppu", PageSize::Page64K),
        page(spu_segments[0]),
        page(spu_segments[1]),
    ])
    .expect("disjoint regions");
    memory.declare_mfc_unmapped(ppu_base, ppu_len);
    memory
}

/// What one getllar did in CellGov.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The events the exception queue holds: cause and MFC_DAR.
    events: Vec<(u32, u64)>,
    /// The refusal the runtime kept for the host, if any.
    kept: Option<MfcCommandError>,
    /// Whether the SPU ran past the command to its stop.
    finished: bool,
}

/// Runs a getllar at `ea` in `memory` from the only thread of a group
/// whose exception event goes to [`QUEUE`].
fn run(memory: GuestMemory, ea: u64) -> Outcome {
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
        kept: rt.take_mfc_exception().map(|e| e.command.error),
        finished,
    }
}

/// CellGov's MFC refuses each command with the console's cause and
/// MFC_DAR. The group's exception event differs for a refused getllar:
/// the kernel's answer to a data-storage refusal on a cacheable page is
/// not modelled, so the runtime keeps the refusal for the host.
///
/// [CBEA p:120 s:9.1.7] a mapping fault raises the MFC data-storage interrupt.
#[test]
fn a_getllar_on_an_unmapped_page_of_the_spu_segments_segment_is_refused_as_on_the_console() {
    let (spu_segments, cases) = console();
    let storage = Some(event::EXCEPTION_MFC_STORAGE);
    // (case, whether the command is a getllar, the transfer's length,
    // the console's cause, or None when the command completed). Sorted
    // by case.
    let rows = [
        (0, false, 128, storage),
        (1, true, 128, storage),
        (2, true, 128, storage),
        (3, false, 16, storage),
        (4, true, 128, storage),
        (5, true, 128, None),
    ];
    for (k, getllar, len, console_cause) in rows {
        let case = &cases[k];
        let line = case.target & !0x7F;
        match console_cause {
            Some(cause) => {
                assert_eq!(case.received, 0, "case {k}: the event came");
                assert_eq!(case.cause, cause, "case {k}");
                let dar = if getllar { line } else { case.target };
                assert_eq!(case.dar, dar, "case {k}: MFC_DAR");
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
        let refusal = console_cause.map(|_| MfcCommandError::DataStorage { ea: case.dar });
        if !getllar {
            let range = ByteRange::new(GuestAddr::new(case.target), len).expect("fits");
            assert_eq!(
                cellgov_dma::range_fault(&memory(spu_segments), range, false),
                refusal,
                "case {k}: the get's refusal"
            );
            continue;
        }
        let want = Outcome {
            events: Vec::new(),
            kept: refusal,
            finished: console_cause.is_none(),
        };
        assert_eq!(
            run(memory(spu_segments), case.target),
            want,
            "case {k}: the known defect changed: CellGov now sends a group \
             event for the data-storage getllar; assert the console's"
        );
    }
}
