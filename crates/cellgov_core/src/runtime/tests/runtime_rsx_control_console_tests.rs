//! The caching attribute of the RSX context window's control block, held
//! to the `spu_rsx_control_getllar` console capture.
//!
//! On the console an SPU getllar on the control register's line raises
//! the MFC data-storage interrupt, and MFC_DAR names the line's first
//! byte. The kernel stops the group's SPU and sends its exception queue
//! the event. The group stays running until the PPU terminates it. A
//! getllar on program data completes. So the console maps the
//! control block caching-inhibited, and CellGov maps it the same way.

use super::driver_queue_flags::fifo_ready;
use crate::rsx::control_register;
use cellgov_ps3_abi::lv2::rsx::region;
use cellgov_ps3_abi::lv2::spu::{event, group_join_cause};
use cellgov_sync::{ReservedLine, RESERVATION_LINE_BYTES};

/// The probe whose capture this file reads.
const PROBE: &str = "spu_rsx_control_getllar";

/// The bytes of one case record in the capture.
const RECORD: usize = 124;

/// The value of word `i` of the probe's program-data line is this value
/// ORed with `i`.
const DATA_VALUE: u32 = 0x5EED_0000;

/// The report marker of a getllar that completed.
const EXIT_DONE: u32 = 0x600D;

/// The atomic status of a getllar that completed.
const GETLLAR_DONE: u32 = 4;

/// One case's answers.
struct Case {
    /// The receive's answer: 0 when the event came.
    received: u32,
    /// The event's source.
    source: u64,
    /// The event's cause.
    cause: u32,
    /// MFC_DAR.
    dar: u64,
    /// How the group's join ended.
    join_cause: u32,
    /// The SPU's report: marker, atomic status, local-store line words
    /// 0, 1 and 16 to 19.
    report: [u32; 8],
    /// The put, get and reference words before the case.
    control_before: [u32; 3],
    /// The same words after the case.
    control_after: [u32; 3],
}

/// The control register's address and the cases of the capture at `path`,
/// which holds `count` cases.
fn console_at(path: &std::path::Path, count: usize) -> (u32, Vec<Case>) {
    let p = cellgov_micro_suite::frame_payload(path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    let pair = |high: usize, low: usize| u64::from(word(high)) << 32 | u64::from(word(low));
    let words = |at: usize| -> [u32; 3] { [word(at), word(at + 4), word(at + 8)] };
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(4), 0, "the queue destroy succeeded");
    assert_eq!(word(8) as usize, count);
    assert_eq!(p.len(), 16 + RECORD * count);
    let cases = (0..count)
        .map(|k| {
            let at = 16 + RECORD * k;
            Case {
                received: word(at),
                source: pair(at + 48, at + 4),
                cause: word(at + 12),
                dar: pair(at + 16, at + 20),
                join_cause: word(at + 32),
                report: core::array::from_fn(|i| word(at + 68 + 4 * i)),
                control_before: words(at + 100),
                control_after: words(at + 112),
            }
        })
        .collect();
    (word(12), cases)
}

/// The capture: the control register's address and the three cases.
fn console() -> (u32, Vec<Case>) {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    console_at(&path, 3)
}

/// The probe whose capture holds the block-wide cases.
const BLOCK_PROBE: &str = "spu_rsx_control_block_getllar";

/// The offset from the control block's base of the line each case of
/// [`BLOCK_PROBE`] names. Case 0 is program data and has no offset.
const BLOCK_LINE_OFFSETS: [u64; 5] = [0x80, 0x1000, 0x1_0000, 0x8_0000, 0xF_FF80];

/// On the console a getllar on each probed line across the control block
/// raises the MFC data-storage interrupt, as the one on the control
/// register's line does. A getllar cannot tell a caching-inhibited page
/// from an unbacked one, and both refuse it. CellGov maps the whole block
/// caching-inhibited, so the same getllar is refused on each line.
///
/// [CBE-Handbook p:284 s:9.8.3.1 Table 9-36] An atomic access to a caching-inhibited page raises the MFC data-storage interrupt.
#[test]
fn every_probed_line_of_the_control_block_refuses_a_getllar_as_on_the_console() {
    let path = cellgov_micro_suite::required_capture!(BLOCK_PROBE, "cgov_frame.bin");
    let (control, cases) = console_at(&path, 1 + BLOCK_LINE_OFFSETS.len());
    let block = u64::from(control) - u64::from(control_register::PUT_OFFSET);
    assert_eq!(block & 0xF_FFFF, 0, "the block starts on a megabyte");

    assert_ne!(cases[0].received, 0, "case 0: no exception event");
    assert_eq!(cases[0].join_cause, group_join_cause::ALL_THREADS_EXIT);
    assert_eq!(cases[0].report[..2], [EXIT_DONE, GETLLAR_DONE], "case 0");

    let rt = fifo_ready();
    let base = u64::from(rt.lv2_host().sys_rsx_context().dma_control_addr);
    for (k, offset) in BLOCK_LINE_OFFSETS.iter().enumerate() {
        let case = &cases[k + 1];
        assert_eq!(case.received, 0, "offset {offset:#x}: the event came");
        assert_eq!(
            case.source,
            event::GROUP_EXCEPTION_KEY,
            "offset {offset:#x}"
        );
        assert_eq!(
            case.cause,
            event::EXCEPTION_MFC_STORAGE,
            "offset {offset:#x}"
        );
        assert_eq!(case.dar, block + offset, "offset {offset:#x}: MFC_DAR");
        assert_eq!(
            case.join_cause,
            group_join_cause::TERMINATED,
            "offset {offset:#x}"
        );
        assert_eq!(case.report, [0; 8], "offset {offset:#x}: the SPU stopped");
        assert_eq!(
            case.control_after, case.control_before,
            "offset {offset:#x}: the FIFO words did not move"
        );
        assert!(
            rt.memory().touches_caching_inhibited(
                ReservedLine::containing(base + offset).addr(),
                RESERVATION_LINE_BYTES
            ),
            "offset {offset:#x}: CellGov's line"
        );
    }
}

/// [CBE-Handbook p:284 s:9.8.3.1 Table 9-36] An atomic access to a caching-inhibited page raises the MFC data-storage interrupt.
#[test]
fn the_control_register_line_is_caching_inhibited_as_on_the_console() {
    let (control, cases) = console();
    assert_eq!(
        control & 0x0FFF_FFFF,
        region::WINDOW_OFFSET + control_register::PUT_OFFSET,
        "the control register sits at the window's put offset"
    );
    let line = u64::from(control) & !(RESERVATION_LINE_BYTES - 1);

    let data = |i: u32| DATA_VALUE | i;
    assert_ne!(cases[0].received, 0, "case 0: no exception event");
    assert_eq!(cases[0].join_cause, group_join_cause::ALL_THREADS_EXIT);
    assert_eq!(
        cases[0].report,
        [
            EXIT_DONE,
            GETLLAR_DONE,
            data(0),
            data(1),
            data(16),
            data(17),
            data(18),
            data(19)
        ],
        "case 0: the report"
    );

    for (k, case) in cases.iter().enumerate().skip(1) {
        assert_eq!(case.received, 0, "case {k}: the event came");
        assert_eq!(case.source, event::GROUP_EXCEPTION_KEY, "case {k}");
        assert_eq!(case.cause, event::EXCEPTION_MFC_STORAGE, "case {k}");
        assert_eq!(case.dar, line, "case {k}: MFC_DAR");
        assert_eq!(case.join_cause, group_join_cause::TERMINATED, "case {k}");
        assert_eq!(case.report, [0; 8], "case {k}: the SPU stopped");
        assert_eq!(
            case.control_after, case.control_before,
            "case {k}: the FIFO words did not move"
        );
    }

    let rt = fifo_ready();
    let base = u64::from(rt.lv2_host().sys_rsx_context().dma_control_addr);
    let cellgov_line = ReservedLine::containing(base + (line & 0xF_FFFF)).addr();
    assert!(
        rt.memory()
            .touches_caching_inhibited(cellgov_line, RESERVATION_LINE_BYTES),
        "the control register's line"
    );
    let driver_info = u64::from(rt.lv2_host().sys_rsx_context().driver_info_addr);
    assert!(
        !rt.memory()
            .touches_caching_inhibited(driver_info, RESERVATION_LINE_BYTES),
        "the driver-info block stays cacheable"
    );
}
