//! The registers that an `lmw`, `lswi` or `lswx` holds at its interrupt,
//! held to the `ppu_invalid_load_kept_registers` capture from the
//! reference console.
//!
//! Each case repeats one case of the probe: its instruction word, its
//! registers and its memory.
//!
//! Facts: `topic:hw.ppu_load_store.loads_before_fault`.

use super::*;
use crate::decode::decode;
use crate::exec::{gprs_kept_at_fault, PpuInterrupt, ProgramCause};

/// The probe's payload: a header, then one record for each case.
const HEADER_WORDS: usize = 24;
const CASE_WORDS: usize = 26;

/// The header words that hold the last four words of the page, and the
/// last four ahead of RSX local memory.
const PAGE_TAIL: std::ops::Range<usize> = 16..20;
const RSX_TAIL: std::ops::Range<usize> = 20..24;

/// The marker of a finished run ("KEPT").
const DONE: u32 = 0x4B45_5054;

/// The event data that the 4.93 kernel gives an illegal-instruction, a
/// data storage and an alignment interrupt.
const EVENT_ILLEGAL: u64 = 0x0400_0000;
const EVENT_DATA_STORAGE: u64 = 0x2000_0000;
const EVENT_ALIGNMENT: u64 = 0x2_0000_0000;

/// Stands for the access address in a case's registers.
const AT: u64 = u64::MAX;

/// What r0, and r28 to r31 where the case does not name them, hold before
/// the load.
const R0: u64 = 0xA0A1_A2A3_B0B1_B200;
const R28: u64 = 0xA0A1_A2A3_B0B1_B21C;
const R29: u64 = 0xA0A1_A2A3_B0B1_B21D;
const R30: u64 = 0xA0A1_A2A3_B0B1_B21E;
const R31: u64 = 0xA0A1_A2A3_B0B1_B21F;

/// Where a case's load starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    /// This byte of the window, which holds the bytes 0x10, 0x11, ...
    Window(u64),
    /// This number of bytes ahead of the end of a mapped page, with no
    /// page after it.
    Page(u64),
    /// This number of bytes ahead of RSX local memory, in a cacheable
    /// page.
    Rsx(u64),
}

/// (instruction word, r28 to r31, r9, XER, start).
type Case = (u32, [u64; 4], u64, u64, Start);

/// The first cases of the probe's table.
const FORMS: [Case; 31] = [
    // lmw r28,0(r30)
    (0xBB9E_0000, [R28, R29, AT, R31], 0, 0, Start::Window(0)),
    // lmw r28,0(r28)
    (0xBB9C_0000, [AT, R29, R30, R31], 0, 0, Start::Window(0)),
    // lswi r28,r30,16
    (0x7F9E_84AA, [R28, R29, AT, R31], 0, 0, Start::Window(0)),
    // lswi r28,r30,10
    (0x7F9E_54AA, [R28, R29, AT, R31], 0, 0, Start::Window(0)),
    // lswi r28,r28,16
    (0x7F9C_84AA, [AT, R29, R30, R31], 0, 0, Start::Window(0)),
    // lswx r28,r30,r9
    (0x7F9E_4C2A, [R28, R29, AT, R31], 0, 16, Start::Window(0)),
    // lswx r28,0,r30
    (0x7F80_F42A, [R28, R29, AT, R31], 0, 16, Start::Window(0)),
    // lswx r28,r31,r29
    (0x7F9F_EC2A, [R28, 0, R30, AT], 0, 16, Start::Window(0)),
    // lswx r28,r29,r31
    (0x7F9D_FC2A, [R28, AT, R30, 0], 0, 16, Start::Window(0)),
    // lswx r28,r28,r9
    (0x7F9C_4C2A, [AT, R29, R30, R31], 0, 16, Start::Window(0)),
    // lswx r28,0,r28
    (0x7F80_E42A, [AT, R29, R30, R31], 0, 16, Start::Window(0)),
    // lmw r28,0(r30)
    (0xBB9E_0000, [R28, R29, AT, R31], 0, 0, Start::Page(4)),
    // lswi r28,r30,16
    (0x7F9E_84AA, [R28, R29, AT, R31], 0, 0, Start::Page(4)),
    // lswi r28,r30,16
    (0x7F9E_84AA, [R28, R29, AT, R31], 0, 0, Start::Page(2)),
    // lmw r28,0(r9)
    (0xBB89_0000, [R28, R29, R30, R31], AT, 0, Start::Page(4)),
    // lswi r28,r9,16
    (0x7F89_84AA, [R28, R29, R30, R31], AT, 0, Start::Page(4)),
    // lswx r28,0,r9
    (0x7F80_4C2A, [R28, R29, R30, R31], AT, 16, Start::Page(4)),
    // lswi r28,r9,16
    (0x7F89_84AA, [R28, R29, R30, R31], AT, 0, Start::Page(2)),
    // lswx r31,0,r9
    (0x7FE0_4C2A, [R28, R29, R30, R31], AT, 8, Start::Window(0)),
    // lswi r30,r9,16
    (0x7FC9_84AA, [R28, R29, R30, R31], AT, 0, Start::Page(12)),
    // lswx r28,r30,r9
    (0x7F9E_4C2A, [R28, R29, AT, R31], 0, 16, Start::Page(4)),
    // lswx r28,0,r30
    (0x7F80_F42A, [R28, R29, AT, R31], 0, 16, Start::Page(4)),
    // lswx r28,r30,r9
    (0x7F9E_4C2A, [R28, R29, AT, R31], 0, 16, Start::Page(2)),
    // lswx r28,0,r9
    (0x7F80_4C2A, [R28, R29, R30, R31], AT, 16, Start::Page(2)),
    // lmw r28,0(r9)
    (0xBB89_0000, [R28, R29, R30, R31], AT, 0, Start::Rsx(4)),
    // lswi r28,r9,16
    (0x7F89_84AA, [R28, R29, R30, R31], AT, 0, Start::Rsx(4)),
    // lswx r28,0,r9
    (0x7F80_4C2A, [R28, R29, R30, R31], AT, 16, Start::Rsx(4)),
    // lmw r28,0(r30)
    (0xBB9E_0000, [R28, R29, AT, R31], 0, 0, Start::Rsx(4)),
    // lswi r28,r9,16
    (0x7F89_84AA, [R28, R29, R30, R31], AT, 0, Start::Rsx(2)),
    // lswx r28,0,r9
    (0x7F80_4C2A, [R28, R29, R30, R31], AT, 16, Start::Rsx(2)),
    // lswi r28,r9,16
    (0x7F89_84AA, [R28, R29, R30, R31], AT, 0, Start::Rsx(6)),
];

/// The probe's table: [`FORMS`], then the unaligned load strings at each
/// distance from the end of their storage.
fn cases() -> Vec<Case> {
    // lswi r28,r9,`count`
    let lswi_r9 = |count: u32, start| {
        let word = 0x7F89_04AA | count << 11;
        (word, [R28, R29, R30, R31], AT, 0, start)
    };
    // lswx r28,0,r9 with a count of `count`
    let lswx_r9 = |count: u64, start| (0x7F80_4C2A, [R28, R29, R30, R31], AT, count, start);
    // lswi r28,r30,16
    let lswi_r30 = |start| (0x7F9E_84AA, [R28, R29, AT, R31], 0, 0, start);
    // (bytes ahead of the page end, the counts).
    let counts = [
        (1, 2..=4),
        (2, 3..=4),
        (3, 4..=4),
        (4, 5..=7),
        (5, 6..=9),
        (6, 7..=10),
        (7, 8..=11),
    ];

    let mut cases = FORMS.to_vec();
    let page = [1, 3, 5, 6, 7, 9, 10, 11, 13, 14, 15].map(Start::Page);
    cases.extend(page.map(|start| lswi_r9(16, start)));
    let rsx = [1, 3, 5, 7, 9, 10, 11, 13, 14, 15].map(Start::Rsx);
    cases.extend(rsx.map(|start| lswi_r9(16, start)));
    cases.extend([Start::Page(6), Start::Rsx(6)].map(|start| lswx_r9(16, start)));
    cases.extend([1, 2, 3].map(Start::Window).map(lswi_r30));
    for (ahead, counts) in counts {
        cases.extend(counts.map(|count| lswi_r9(count, Start::Page(ahead))));
    }
    cases.extend([5, 6, 7, 9, 10, 11].map(Start::Page).map(lswi_r30));
    let short_lswx = |(ahead, count)| lswx_r9(count, Start::Page(ahead));
    cases.extend([(4, 5), (4, 6), (4, 7), (5, 6), (5, 7), (5, 8)].map(short_lswx));
    cases.extend([(6, 7), (6, 8), (9, 10)].map(short_lswx));
    // (bytes ahead of RSX local memory, the count).
    let rsx = [
        (4, 5),
        (4, 6),
        (4, 7),
        (5, 6),
        (5, 7),
        (5, 8),
        (6, 7),
        (6, 8),
    ];
    cases.extend(rsx.map(|(ahead, count)| lswi_r9(count, Start::Rsx(ahead))));
    cases.extend(rsx.map(|(ahead, count)| lswx_r9(count.into(), Start::Rsx(ahead))));
    // lswx r28,r30,r9 and lswx r28,0,r30 with a count of 16
    let lswx_r30_r9 = |start| (0x7F9E_4C2A, [R28, R29, AT, R31], 0, 16, start);
    let lswx_0_r30 = |start| (0x7F80_F42A, [R28, R29, AT, R31], 0, 16, start);
    let rsx = [2, 4, 5, 6, 7, 8, 9].map(Start::Rsx);
    cases.extend(rsx.map(lswi_r30));
    cases.extend(rsx.map(lswx_r30_r9));
    cases.extend(rsx.map(lswx_0_r30));
    let window = [1, 2, 3].map(Start::Window);
    let page = [5, 6, 7, 9].map(Start::Page);
    let unaligned = || window.into_iter().chain(page);
    cases.extend(unaligned().map(lswx_r30_r9));
    cases.extend(unaligned().map(lswx_0_r30));
    cases
}

/// The probe's payload with `cases` cases, as big-endian u32 words.
fn words(cases: usize) -> Vec<u32> {
    let path =
        cellgov_micro_suite::required_capture!("ppu_invalid_load_kept_registers", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let words = HEADER_WORDS + CASE_WORDS * cases;
    assert_eq!(payload.len(), 4 * words, "payload length");
    payload
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| u32::from_be_bytes(*w))
        .collect()
}

/// The bytes of `words` in memory.
fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_be_bytes()).collect()
}

/// CellGov's verdict and r28 to r31 and r0 after `case`, whose load starts
/// at `ea`. `header` is the payload's header, which gives the words that
/// the page and RSX cases load.
fn run(case: &Case, ea: u64, header: &[u32]) -> (ExecuteVerdict, [u64; 5]) {
    let &(word, r28_31, r9, xer, start) = case;
    let at = |value| if value == AT { ea } else { value };
    let mut state = PpuState::new();
    for (r, value) in (28..).zip(r28_31) {
        state.set_gpr(r, at(value));
    }
    state.set_gpr(0, R0);
    state.set_gpr(9, at(r9));
    state.set_xer(xer);
    let (base, mem): (u64, Vec<u8>) = match start {
        Start::Window(offset) => (ea - offset, (0x10..0x50).collect()),
        Start::Page(ahead) => (ea + ahead - 16, bytes(&header[PAGE_TAIL])),
        Start::Rsx(ahead) => (ea + ahead - 16, bytes(&header[RSX_TAIL])),
    };
    let mut views = vec![cellgov_mem::RegionView::plain(base, &mem)];
    let local = [0u8; 64];
    if matches!(start, Start::Rsx(_)) {
        views.push(cellgov_mem::RegionView {
            caching_inhibited: true,
            ..cellgov_mem::RegionView::plain(base + 16, &local)
        });
    }
    let insn = decode(word).expect("a load the decoder knows");
    let before = *state.gpr.as_array();
    let verdict = execute(
        &insn,
        &mut state,
        uid(),
        &views,
        &mut Vec::new(),
        &mut StoreBuffer::new(),
    );
    // Each word that a case loads differs from the preset it replaces, so
    // the GPRs that changed are the ones the load kept.
    let mut kept: Vec<usize> = gprs_kept_at_fault(&insn, &state, &verdict).collect();
    kept.sort_unstable();
    let changed: Vec<usize> = (0..32).filter(|&r| state.gpr[r] != before[r]).collect();
    assert_eq!(kept, changed, "{case:x?}: the kept GPRs");
    (verdict, [28, 29, 30, 31, 0].map(|r| state.gpr[r]))
}

#[test]
fn a_load_multiple_or_string_holds_the_console_registers_at_its_interrupt() {
    let cases = cases();
    assert_eq!(cases.len(), 144);
    let words = words(cases.len());
    assert_eq!((words[0], words[1]), (DONE, 0), "every case ran");
    for (c, case) in cases.iter().enumerate() {
        let record = &words[HEADER_WORDS + CASE_WORDS * c..][..CASE_WORDS];
        let double = |i: usize| (u64::from(record[i]) << 32) | u64::from(record[i + 1]);
        let label = format!("case {c}, {case:x?}");
        // The event is the child's, the child stopped at the case's load,
        // and every register read answered.
        assert_eq!((record[1], record[6]), (1, 1), "{label}: the event");
        assert_eq!((record[9], record[10]), (1, 0), "{label}: the reads");

        let (verdict, gprs) = run(case, u64::from(record[19]), &words[..HEADER_WORDS]);
        let console = [11, 13, 15, 17, 24].map(double);
        assert_eq!(gprs, console, "{label}: r28 to r31 and r0");
        let (event, dar) = match verdict {
            ExecuteVerdict::Fault(PpuFault::Interrupt(PpuInterrupt::Program(
                ProgramCause::Illegal(_),
            ))) => (EVENT_ILLEGAL, 0),
            ExecuteVerdict::MemFault(cellgov_mem::MemError::Unmapped(refused)) => {
                (EVENT_DATA_STORAGE, refused.addr)
            }
            ExecuteVerdict::Fault(PpuFault::Interrupt(PpuInterrupt::Alignment {
                ea,
                store: false,
            })) => (EVENT_ALIGNMENT, ea),
            other => panic!("{label}: {other:?}"),
        };
        assert_eq!((double(4), double(7)), (event, dar), "{label}");
    }
}
