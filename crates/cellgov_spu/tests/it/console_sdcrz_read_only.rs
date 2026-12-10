//! An sdcrz whose blocks start in a writable page and run into the page
//! of the program's read-only data, as the `spu_mfc_sdcrz_rodata` capture
//! shows it, run through the runtime.
//!
//! The console refuses an sdcrz that reaches the read-only page with the
//! MFC data-storage interrupt, MFC_DAR at the first byte of the page, and
//! zeroes the blocks in front of the page first. An sdcrz of the block in
//! front of the page completes, and one of the block at the page alone
//! writes nothing.

use cellgov_core::Runtime;
use cellgov_lv2::GroupState;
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
const PROBE: &str = "spu_mfc_sdcrz_rodata";

/// The bytes of one case record in the capture.
const RECORD: usize = 96;

/// The words the probe fills the 128 bytes in front of the page with
/// start at this value and count up.
const BELOW_FILL: u32 = 0x7A11_0000;

/// The local-store line the command names.
const LS_LINE: u32 = 0x400;

/// The tag group the command uses.
const TAG: u32 = 1;

/// The exception queue the tests connect.
const QUEUE: u32 = 0x8500_0001;

/// The report marker of a command that completed.
const EXIT_DONE: u32 = 0x600D;

/// The offsets from the page's first byte of the words the probe reads
/// after each case.
const WATCH: [i64; 6] = [-128, -68, -64, -20, -16, -4];

/// One case's answers on the console.
struct Case {
    /// The receive's answer: 0 when the event came.
    received: u32,
    /// The event's cause.
    cause: u32,
    /// MFC_DAR.
    dar: u64,
    /// The SPU's report marker: 0x600D when the report landed, else 0.
    marker: u32,
    /// The size the SPU reported.
    size: u32,
    /// The words at [`WATCH`] afterwards.
    words: Vec<u32>,
    /// The sdcrz's address.
    target: u64,
}

/// The capture: the read-only page's address and its four cases.
fn console() -> (u64, Vec<Case>) {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let p = cellgov_micro_suite::frame_payload(&path);
    let word = |at: usize| u32::from_be_bytes(p[at..at + 4].try_into().expect("4 bytes"));
    assert_eq!(word(0), 0, "no step of the probe failed");
    assert_eq!(word(4), 0, "the queue destroy succeeded");
    let count = word(8) as usize;
    assert_eq!(count, 4);
    assert_eq!(p.len(), 16 + RECORD * count);
    let cases = (0..count)
        .map(|k| {
            let at = 16 + RECORD * k;
            Case {
                received: word(at),
                cause: word(at + 12),
                dar: u64::from(word(at + 16)) << 32 | u64::from(word(at + 20)),
                marker: word(at + 48),
                size: word(at + 72),
                words: std::iter::once(word(at + 60))
                    .chain((0..5).map(|i| word(at + 76 + 4 * i)))
                    .collect(),
                target: u64::from(word(at + 68)),
            }
        })
        .collect();
    (u64::from(word(12)), cases)
}

/// What one sdcrz did in CellGov.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    /// The events the exception queue holds: cause and MFC_DAR.
    events: Vec<(u32, u64)>,
    /// Whether the runtime kept an MFC exception for the host.
    kept: bool,
    /// The words at [`WATCH`] afterwards.
    words: Vec<u32>,
}

/// Runs an sdcrz of `size` bytes at `ea` from the only thread of a group
/// whose exception event goes to [`QUEUE`]. Memory holds a writable page
/// whose last 128 bytes hold the probe's fill, and the protected read-only
/// page at `page`.
fn run(page: u64, ea: u64, size: u32) -> Outcome {
    let mut memory = GuestMemory::from_regions(vec![
        Region::new(page - 0x1_0000, 0x1_0000, "read-write", PageSize::Page64K),
        Region::new(page, 0x1_0000, "main", PageSize::Page64K),
    ])
    .expect("the regions are disjoint");
    for i in 0..32u32 {
        let word = ByteRange::new(GuestAddr::new(page - 128 + 4 * u64::from(i)), 4).expect("range");
        memory
            .apply_commit(word, &(BELOW_FILL + i).to_be_bytes())
            .expect("the loader writes the word");
    }
    memory.declare_read_only(page, 0x1_0000);
    memory.protect_read_only();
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
    groups.get_mut(group).expect("the group").state = GroupState::Running;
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
    let kept = rt.take_mfc_exception().is_some();
    let words = WATCH
        .iter()
        .map(|&offset| {
            let at =
                ByteRange::new(GuestAddr::new(page.wrapping_add_signed(offset)), 4).expect("range");
            let word = rt.memory().read(at).expect("the word is backed");
            u32::from_be_bytes(word[..].try_into().expect("4 bytes"))
        })
        .collect();
    Outcome {
        events,
        kept,
        words,
    }
}

/// The words in front of the page that the probe's fill leaves, with the
/// first `zeroed` bytes in front of the page's line zeroed from the line's
/// start.
fn words_after(zeroed: u64) -> Vec<u32> {
    WATCH
        .iter()
        .map(|&offset| {
            if (offset + 128) as u64 >= zeroed {
                BELOW_FILL + ((offset + 128) / 4) as u32
            } else {
                0
            }
        })
        .collect()
}

/// [CBEA p:64 s:7.7.3] sdcrz sets to zero every byte of the data block that contains an addressed byte.
/// [CBEA p:120 s:9.1.7] a protection violation raises the MFC data-storage interrupt.
#[test]
fn an_sdcrz_that_runs_into_read_only_data_zeroes_the_blocks_in_front_of_it_as_on_the_console() {
    // (case, bytes in front of the page where the sdcrz starts, its size,
    // the bytes in front of the page the console zeroes, whether the
    // console refused it). Sorted by case.
    let rows: [(usize, u64, u32, u64, bool); 3] = [
        (0, 128, 128, 128, false),
        (1, 128, 256, 128, true),
        (3, 0, 128, 0, true),
    ];
    let (page, cases) = console();
    for (k, below, size, zeroed, refused) in rows {
        let case = &cases[k];
        assert_eq!(case.target, page - below, "case {k}: the address");
        assert_eq!(case.size, size, "case {k}: the size");
        assert_eq!(
            case.words,
            words_after(zeroed),
            "case {k}: the console's words"
        );
        if refused {
            assert_eq!(case.received, 0, "case {k}: the event came");
            assert_eq!(case.cause, event::EXCEPTION_MFC_STORAGE, "case {k}");
            assert_eq!(case.dar, page, "case {k}: MFC_DAR");
            assert_eq!(case.marker, 0, "case {k}: the SPU stopped at the sdcrz");
        } else {
            assert_ne!(case.received, 0, "case {k}: no event");
            assert_eq!(case.marker, EXIT_DONE, "case {k}: the sdcrz completed");
        }
        let cellgov = run(page, page - below, size);
        assert_eq!(cellgov.words, case.words, "case {k}: the words afterwards");
        if !refused {
            assert_eq!(
                (cellgov.events, cellgov.kept),
                (vec![], false),
                "case {k}: the sdcrz completes"
            );
        }
    }
}

/// The console sends the group the data-storage event for an sdcrz that
/// the read-only page refuses, as it does for a put. CellGov keeps the
/// refusal for the host and sends the group nothing.
#[test]
fn a_refused_sdcrz_sends_the_group_no_event_where_the_console_sends_the_storage_event() {
    // The cases the console refused. Sorted by case.
    let (page, cases) = console();
    for k in [1, 3] {
        let case = &cases[k];
        assert_eq!(case.received, 0, "case {k}: the event came");
        assert_eq!(case.cause, event::EXCEPTION_MFC_STORAGE, "case {k}");
        assert_eq!(case.dar, page, "case {k}: MFC_DAR");
        let cellgov = run(page, case.target, case.size);
        assert_eq!(
            (cellgov.events, cellgov.kept),
            (vec![], true),
            "case {k}: the known difference changed: assert the console's \
             event and no exception kept for the host"
        );
    }
}

/// An sdcrz of 32 bytes that starts 16 bytes in front of the page
/// completes on the console and writes nothing, where the blocks the
/// range touches include the page's first. CellGov zeroes the block in
/// front of the page and refuses the sdcrz at the page.
#[test]
fn an_sdcrz_of_a_part_of_a_block_in_front_of_read_only_data_differs_from_the_console() {
    let (page, cases) = console();
    let case = &cases[2];
    assert_eq!(case.target, page - 16, "the address");
    assert_eq!(case.size, 32, "the size");
    assert_ne!(case.received, 0, "no event");
    assert_eq!(case.marker, EXIT_DONE, "the sdcrz completed");
    assert_eq!(case.words, words_after(0), "the console writes nothing");
    let cellgov = run(page, page - 16, 32);
    assert_eq!(
        (cellgov.events, cellgov.kept, cellgov.words),
        (vec![], true, words_after(128)),
        "the known difference changed: assert the console's outcome, the \
         words kept and no exception"
    );
}
