//! SPU commands on addresses beyond the program's text and PPU data
//! pages, as the `spu_mfc_segment_edges` capture shows them.
//!
//! The console raises the data-storage cause for a transfer on a page
//! that the program does not map, in the 256 MB effective segment that
//! holds its SPU segments, and the data-segment cause for a transfer on
//! the PPU thread's stack. CellGov raises the data-segment cause for the
//! first, because no region backs the page, and moves the bytes of the
//! second, because a region backs the stack.

use cellgov_dma::DmaDirection;
use cellgov_mem::{PageSize, Region};
use cellgov_ps3_abi::lv2::spu::{event, group_join_cause};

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

/// The data-storage cause on a page of the effective segment that holds
/// the program's SPU segments but that nothing maps, and the data-segment
/// cause on the PPU thread's stack, are the console's answers where
/// CellGov differs.
#[test]
fn spu_commands_beyond_the_program_segments_answer_as_on_the_console_but_on_unmapped_pages_and_the_stack(
) {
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
    let storage = Some(event::EXCEPTION_MFC_STORAGE);
    let segment = Some(event::EXCEPTION_MFC_SEGMENT);
    // (case, direction, the console's cause, or None when the command
    // completed, CellGov's cause, or None when the command completes).
    // Sorted by case.
    let rows = [
        (0, DmaDirection::Put, None, None),
        (1, DmaDirection::Get, storage, segment),
        (2, DmaDirection::Get, storage, segment),
        (3, DmaDirection::Get, None, None),
        (6, DmaDirection::Put, segment, None),
        (7, DmaDirection::Put, None, None),
    ];
    for (k, direction, console_cause, cellgov_cause) in rows {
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
        let (events, kept, word) = run_on(
            regions(),
            Issue::new(direction, case.target),
            anchor + 0x100,
            false,
            &[],
            &[],
        );
        let causes: Vec<(u32, u64)> = events
            .iter()
            .map(|&(_, data2, data3)| ((data2 & 0xFFFF_FFFF) as u32, data3))
            .collect();
        let want: Vec<(u32, u64)> = cellgov_cause
            .map(|c| (c, case.target))
            .into_iter()
            .collect();
        assert_eq!(
            causes, want,
            "case {k}: the known defect changed: CellGov's answer now differs \
             from {:?}; assert the console's",
            cellgov_cause
        );
        assert!(!kept, "case {k}: no exception is kept for the host");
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
