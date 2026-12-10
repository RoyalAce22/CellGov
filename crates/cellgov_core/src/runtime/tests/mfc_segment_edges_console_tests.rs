//! SPU commands on addresses beyond the program's text and PPU data
//! pages, as the `spu_mfc_segment_edges` capture shows them.
//!
//! The console raises the data-storage cause for a transfer on a page
//! that the program does not map, in the 256 MB effective segment that
//! holds its SPU segments, and the data-segment cause for a transfer on
//! the PPU thread's stack. CellGov's MFC refuses the first as the console
//! does. It moves the bytes of the second, because a region backs the
//! stack.

use cellgov_dma::{translation_fault, DmaCompletion, DmaDirection, DmaRequest, MfcCommandError};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::lv2::spu::{event, group_join_cause};
use cellgov_time::GuestTicks;

use super::mfc_exception_console_tests::{run_on, Issue, EXIT_DONE, FILL};

/// The probe whose capture this file replays.
const PROBE: &str = "spu_mfc_segment_edges";

/// The bytes before the case records, and each record's length.
const HEADER: usize = 80;
const RECORD: usize = 72;

/// The case count of the capture.
const CASES: usize = 8;

/// The first word of the stack line that the probe marks before a case.
const STACK_MARK: u32 = 0x5EED_0006;

/// One case's answers.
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
    /// The line's first word after the case, for the cases that read it.
    after: u32,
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
                after: word(at + 60),
                target: u64::from(word(at + 68)),
            }
        })
        .collect()
}

/// The cause and MFC_DAR of the refusal that CellGov's MFC raises for a
/// 128-byte transfer at `ea` in `memory`, or `None` when it raises none.
fn refusal(memory: &GuestMemory, direction: DmaDirection, ea: u64) -> Option<(u32, u64)> {
    let span = |addr| ByteRange::new(GuestAddr::new(addr), 128).expect("fits");
    let (src, dst) = match direction {
        DmaDirection::Put => (span(0), span(ea)),
        DmaDirection::Get => (span(ea), span(0)),
    };
    let request = DmaRequest::new(direction, src, dst, UnitId::new(0)).expect("equal lengths");
    let completion = DmaCompletion::new(request, GuestTicks::ZERO);
    match translation_fault(memory, &completion, direction == DmaDirection::Put)? {
        MfcCommandError::DataSegment { ea } => Some((event::EXCEPTION_MFC_SEGMENT, ea)),
        MfcCommandError::DataStorage { ea } => Some((event::EXCEPTION_MFC_STORAGE, ea)),
        other => panic!("not a translation fault: {other:?}"),
    }
}

/// CellGov's MFC raises the console's cause and MFC_DAR for each case
/// but the PPU thread's stack, whose region CellGov backs. The group's
/// exception event differs on the unmapped pages: the kernel's answer to
/// a data-storage refusal there is not modelled, so the runtime keeps
/// the refusal for the host.
#[test]
fn spu_commands_beyond_the_program_segments_are_refused_as_on_the_console_but_on_the_stack() {
    let cases = console();
    let anchor = 0x3000_0000;
    let region_of =
        |target: u64, len: usize| Region::new(target & !0xFFFF, len, "main", PageSize::Page64K);
    let regions = || {
        vec![
            Region::new(0, 0x1_0000, "data", PageSize::Page64K),
            region_of(cases[0].target, 0x10_0000),
            Region::new(anchor, 0x1_0000, "read-only", PageSize::Page64K),
            region_of(cases[7].target, 0x10_0000),
            region_of(cases[6].target, 0x1_0000),
        ]
    };
    // The loader records the program's text and PPU data, which carry no
    // SPU flag, as spans that the MFC does not translate.
    let mfc_unmapped = [(0, 0x1_0000)];
    let storage = Some(event::EXCEPTION_MFC_STORAGE);
    let segment = Some(event::EXCEPTION_MFC_SEGMENT);
    // (case, direction, the console's cause, or None when the command
    // completed, CellGov's refusal cause, the cause of CellGov's group
    // event, whether CellGov keeps the refusal for the host). Sorted by
    // case.
    let rows = [
        (0, DmaDirection::Put, None, None, None, false),
        (1, DmaDirection::Get, storage, storage, None, true),
        (2, DmaDirection::Get, storage, storage, None, true),
        (3, DmaDirection::Get, None, None, None, false),
        (6, DmaDirection::Put, segment, None, None, false),
        (7, DmaDirection::Put, None, None, None, false),
    ];
    for (k, direction, console_cause, cellgov_cause, event_cause, kept_for_host) in rows {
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
                assert_eq!(case.join_cause, group_join_cause::ALL_THREADS_EXIT);
                assert_eq!(case.marker, EXIT_DONE, "case {k}: the command completed");
            }
        }
        let mut memory = GuestMemory::from_regions(regions()).expect("disjoint regions");
        for &(base, len) in &mfc_unmapped {
            memory.declare_mfc_unmapped(base, len);
        }
        assert_eq!(
            refusal(&memory, direction, case.target),
            cellgov_cause.map(|c| (c, case.target)),
            "case {k}: the known defect on the stack changed: CellGov's MFC \
             refusal now differs from {cellgov_cause:?}; assert the console's"
        );
        let (events, kept, word) = run_on(
            regions(),
            Issue::new(direction, case.target),
            anchor + 0x100,
            false,
            &[],
            &mfc_unmapped,
        );
        let causes: Vec<(u32, u64)> = events
            .iter()
            .map(|&(_, data2, data3)| ((data2 & 0xFFFF_FFFF) as u32, data3))
            .collect();
        let want: Vec<(u32, u64)> = event_cause.map(|c| (c, case.target)).into_iter().collect();
        assert_eq!(
            (causes, kept),
            (want, kept_for_host),
            "case {k}: the known defect changed: CellGov's group event now \
             differs from {event_cause:?}; assert the console's"
        );
        if direction == DmaDirection::Put && cellgov_cause.is_none() {
            assert_eq!(word, Some(FILL), "case {k}: the put landed in CellGov");
        }
    }

    // The console leaves the stack line as the PPU marked it and lands
    // the other two puts.
    assert_eq!(cases[0].after, FILL, "case 0: the put landed");
    assert_eq!(cases[6].after, STACK_MARK, "case 6: the put was refused");
    assert_eq!(cases[7].after, FILL, "case 7: the put landed");
}
