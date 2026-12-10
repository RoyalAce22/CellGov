//! An sdcrz whose size is off a multiple of 16 bytes, or smaller than one
//! block, at an unmapped page and past the effective-address limit, as
//! the `spu_mfc_sdcrz_edges` capture shows it, run through the runtime.
//!
//! The console counts whole 128-byte blocks from the block of the
//! address, rounding the size down, and checks no alignment of the size.
//! An sdcrz that counts no whole block is a zero-length transfer: it
//! completes at an address on an unmapped page or past the limit, with
//! no fault. The console refuses an sdcrz of one block there, as it refuses
//! a put.

use cellgov_core::Runtime;
use cellgov_dma::MfcCommandError;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_ps3_abi::hw::spu::{
    MFC_CMD, MFC_EAH, MFC_EAL, MFC_LSA, MFC_RD_TAG_STAT, MFC_SDCRZ, MFC_SIZE, MFC_TAG_ID,
    MFC_WR_TAG_MASK, MFC_WR_TAG_UPDATE,
};
use cellgov_ps3_abi::lv2::spu::event;
use cellgov_time::Budget;

use crate::asm::{rdch, stop, wrch};
use crate::support::loaded_spu;

/// The probe whose capture this file replays.
const PROBE: &str = "spu_mfc_sdcrz_edges";

/// The bytes of the capture's header.
const HEADER: usize = 32;

/// The bytes of one case record in the capture.
const RECORD: usize = 64;

/// The case count of the capture.
const CASES: usize = 15;

/// The words of the buffer.
const WORDS: u32 = 128;

/// The words of the last line of the mapped page.
const LINE_WORDS: u32 = 32;

/// The value the probe fills buffer word `i` with is this plus `i`.
const BUFFER_FILL: u32 = 0x5A00_0000;

/// The value the probe fills line word `i` with is this plus `i`.
const LINE_FILL: u32 = 0x7A11_0000;

/// The local-store line the command names.
const LS_LINE: u32 = 0x400;

/// The tag group the command uses.
const TAG: u32 = 1;

/// The report marker of a command that completed.
const EXIT_DONE: u32 = 0x600D;

/// The exception queue the tests connect.
const QUEUE: u32 = 0x8500_0001;

/// The address past the effective-address limit that cases 12 to 14 name.
const PAST_LIMIT: u64 = 0x0000_0400_0001_0000;

/// One case's answers on the console.
struct Case {
    /// The receive's answer: 0 when the event came.
    received: u32,
    /// The event's cause.
    cause: u32,
    /// MFC_DAR.
    dar: u64,
    /// The SPU's report marker.
    marker: u32,
    /// The sdcrz's address.
    target: u64,
    /// The sdcrz's size.
    size: u32,
    /// Bit q is set when quadword q of the buffer reads zero.
    zeroed: u32,
    /// Bit q is set when a word of quadword q of the buffer differs.
    changed: u32,
    /// Bit q is set when quadword q of the last line reads zero.
    line_zeroed: u32,
    /// Bit q is set when a word of quadword q of the last line differs.
    line_changed: u32,
}

/// The capture: the buffer's address, the last line's address, the
/// unmapped page's address and the cases.
fn console() -> (u64, u64, u64, Vec<Case>) {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(4), 0, "the queue destroy succeeded");
    assert_eq!(word(8) as usize, CASES);
    assert_eq!(p.len(), HEADER + RECORD * CASES);
    let cases = (0..CASES)
        .map(|k| {
            let at = HEADER + RECORD * k;
            Case {
                received: word(at),
                cause: word(at + 4),
                dar: u64::from(word(at + 8)) << 32 | u64::from(word(at + 12)),
                marker: word(at + 24),
                target: u64::from(word(at + 32)) << 32 | u64::from(word(at + 36)),
                size: word(at + 40),
                zeroed: word(at + 44),
                changed: word(at + 48),
                line_zeroed: word(at + 52),
                line_changed: word(at + 56),
            }
        })
        .collect();
    (
        u64::from(word(12)),
        u64::from(word(16)),
        u64::from(word(20)),
        cases,
    )
}

/// What one sdcrz did in CellGov.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The events the exception queue holds: cause and MFC_DAR.
    events: Vec<(u32, u64)>,
    /// The exception the runtime kept for the host.
    kept: Option<MfcCommandError>,
    /// Bit q is set when quadword q of the buffer reads zero.
    zeroed: u32,
    /// Bit q is set when quadword q of the last line reads zero.
    line_zeroed: u32,
}

/// Runs an sdcrz of `size` bytes at `ea` from the only thread of a group
/// whose exception event goes to [`QUEUE`]. Memory holds the 64 KiB page
/// of the buffer at `base` and the page whose last line is at `line`,
/// both filled with the probe's words, and nothing at `line + 128`.
fn run(base: u64, line: u64, ea: u64, size: u32) -> Outcome {
    let buffer_page = base & !0xFFFF;
    let line_page = line & !0xFFFF;
    assert_ne!(
        buffer_page, line_page,
        "the buffer is not on the line's page"
    );
    let mut memory = GuestMemory::from_regions(vec![
        Region::new(buffer_page, 0x1_0000, "buffer", PageSize::Page64K),
        Region::new(line_page, 0x1_0000, "line", PageSize::Page64K),
    ])
    .expect("the regions are disjoint");
    let fill = |memory: &mut GuestMemory, at: u64, first: u32, words: u32| {
        for i in 0..words {
            let word = ByteRange::new(GuestAddr::new(at + 4 * u64::from(i)), 4).expect("range");
            memory
                .apply_commit(word, &(first + i).to_be_bytes())
                .expect("the loader writes the word");
        }
    };
    fill(&mut memory, base, BUFFER_FILL, WORDS);
    fill(&mut memory, line, LINE_FILL, LINE_WORDS);
    let mut rt = Runtime::new(memory, Budget::new(200), 800);
    let program = [
        wrch(MFC_LSA, 10),
        wrch(MFC_EAH, 11),
        wrch(MFC_EAL, 12),
        wrch(MFC_SIZE, 13),
        wrch(MFC_TAG_ID, 14),
        wrch(MFC_CMD, 20),
        wrch(MFC_WR_TAG_MASK, 15),
        wrch(MFC_WR_TAG_UPDATE, 16),
        rdch(31, MFC_RD_TAG_STAT),
        stop(0),
    ];
    // The local-store address shares the effective address's offset in
    // its line, as the probe's program gives it.
    let regs = [
        (10, LS_LINE + (ea & 0x7F) as u32),
        (11, (ea >> 32) as u32),
        (12, ea as u32),
        (13, size),
        (14, TAG),
        (15, 1 << TAG),
        // Wait for every group the mask names.
        (16, 2),
        (20, MFC_SDCRZ),
    ];
    let unit = rt.register_unit_with(|id| loaded_spu(id, &program, &regs));
    let host = rt.lv2_host_mut();
    assert!(host.event_queues_mut().create_with_id(QUEUE, 8));
    let groups = host.thread_groups_mut();
    let group = groups.create(1).expect("a group id");
    groups.get_mut(group).expect("the group").state = cellgov_lv2::GroupState::Running;
    groups.record_spu(unit, group, 0).expect("slot 0");
    assert!(groups.set_group_event_queue(group, event::GROUP_EXCEPTION, Some(QUEUE)));
    for _ in 0..200 {
        let Ok(mut step) = rt.step() else { break };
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
    let kept = rt
        .take_mfc_exception()
        .map(|exception| exception.command.error);
    let mask = |at: u64, quadwords: u64| {
        (0..quadwords).fold(0u32, |mask, q| {
            let range = ByteRange::new(GuestAddr::new(at + 16 * q), 16).expect("range");
            let zero = rt
                .memory()
                .read(range)
                .expect("the quadword is backed")
                .iter()
                .all(|&b| b == 0);
            mask | (u32::from(zero) << q)
        })
    };
    Outcome {
        events,
        kept,
        zeroed: mask(base, u64::from(WORDS / 4)),
        line_zeroed: mask(line, u64::from(LINE_WORDS / 4)),
    }
}

/// [CBEA p:62 s:7.7] the storage control commands affect the bytes the transfer size names.
/// The `spu_mfc_sdcrz_sizes` capture settles the sizes that are multiples
/// of 16; this capture adds the sizes that are not, and the sizes below
/// one block at an address no transfer can reach.
#[test]
fn an_sdcrz_counts_whole_blocks_of_any_size_and_completes_below_one_block_anywhere_as_on_the_console(
) {
    let (base, line, page, cases) = console();
    assert_eq!(base % 128, 0, "the buffer starts on a block");
    assert_eq!(page, line + 128, "the page follows the last line");
    // The quadwords of buffer block b (b = 0 to 3).
    let block = |b: u32| 0xFFu32 << (8 * b);
    // (case, address, size, the buffer's quadwords the console zeroes,
    // the last line's quadwords it zeroes). The cases the console
    // refuses are in the next test. Sorted by case.
    let rows: [(usize, u64, u32, u32, u32); 13] = [
        (0, base + 128, 1, 0, 0),
        (1, base + 128, 8, 0, 0),
        (2, base + 128, 17, 0, 0),
        (3, base + 128, 129, block(1), 0),
        (4, base + 128, 255, block(1), 0),
        (5, base + 128, 271, block(1) | block(2), 0),
        (6, base + 144, 143, block(1), 0),
        (7, base + 128, 3, 0, 0),
        (8, line, 128, 0, 0xFF),
        (9, page, 16, 0, 0),
        (10, page, 127, 0, 0),
        (12, PAST_LIMIT, 16, 0, 0),
        (13, PAST_LIMIT, 127, 0, 0),
    ];
    for (k, ea, size, zeroed, line_zeroed) in rows {
        let case = &cases[k];
        assert_eq!(case.target, ea, "case {k}: the address");
        assert_eq!(case.size, size, "case {k}: the size");
        assert_ne!(case.received, 0, "case {k}: no event");
        assert_eq!(case.marker, EXIT_DONE, "case {k}: the sdcrz completed");
        assert_eq!(case.zeroed, zeroed, "case {k}: the console's buffer");
        assert_eq!(case.changed, zeroed, "case {k}: the console's other words");
        assert_eq!(
            case.line_zeroed, line_zeroed,
            "case {k}: the console's line"
        );
        assert_eq!(
            case.line_changed, line_zeroed,
            "case {k}: the console's other line words"
        );
        assert_eq!(
            run(base, line, ea, size),
            Outcome {
                events: vec![],
                kept: None,
                zeroed,
                line_zeroed,
            },
            "case {k}: CellGov"
        );
    }
}

/// [CBEA p:120 s:9.1.7] a segment fault raises the MFC data-segment interrupt.
#[test]
fn an_sdcrz_of_a_block_past_the_limit_raises_the_segment_event_as_on_the_console() {
    let (base, line, _, cases) = console();
    let case = &cases[14];
    assert_eq!(case.target, PAST_LIMIT, "the address");
    assert_eq!(case.size, 128, "the size");
    assert_eq!(case.received, 0, "the event came");
    assert_eq!(case.cause, event::EXCEPTION_MFC_SEGMENT, "the cause");
    assert_eq!(case.dar, PAST_LIMIT, "MFC_DAR");
    assert_eq!(case.marker, 0, "the SPU stopped at the sdcrz");
    assert_eq!(case.changed, 0, "the buffer kept its words");
    assert_eq!(case.line_changed, 0, "the line kept its words");
    assert_eq!(
        run(base, line, case.target, case.size),
        Outcome {
            events: vec![(case.cause, case.dar)],
            kept: None,
            zeroed: 0,
            line_zeroed: 0,
        },
        "CellGov's event"
    );
}

/// [CBEA p:120 s:9.1.7] a mapping fault raises the MFC data-storage interrupt.
/// The console refuses an sdcrz of a block at an unmapped page with the
/// data-storage cause, MFC_DAR at the address, and the SPU waits on its
/// tag. CellGov refuses it at the same address and class, keeps the
/// refusal for the host and sends the group no event.
#[test]
fn a_refused_sdcrz_at_an_unmapped_page_sends_the_group_no_event_where_the_console_sends_the_storage_event(
) {
    let (base, line, page, cases) = console();
    let case = &cases[11];
    assert_eq!(case.target, page, "the address");
    assert_eq!(case.size, 128, "the size");
    assert_eq!(case.received, 0, "the event came");
    assert_eq!(case.cause, event::EXCEPTION_MFC_STORAGE, "the cause");
    assert_eq!(case.dar, page, "MFC_DAR");
    assert_eq!(case.marker, 0, "the SPU stopped at the sdcrz");
    assert_eq!(case.changed, 0, "the buffer kept its words");
    assert_eq!(case.line_changed, 0, "the line kept its words");
    assert_eq!(
        run(base, line, case.target, case.size),
        Outcome {
            events: vec![],
            kept: Some(MfcCommandError::DataStorage { ea: page }),
            zeroed: 0,
            line_zeroed: 0,
        },
        "the known difference changed: assert the console's event"
    );
}
