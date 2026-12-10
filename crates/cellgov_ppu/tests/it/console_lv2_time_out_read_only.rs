//! `sys_time_get_current_time` with one output word in the program's
//! read-only data, checked against the `lv2_time_out_read_only` console
//! capture.
//!
//! The console writes the words in order, and returns EFAULT for the one
//! that the read-only page refuses. The seconds word lands when the
//! nanoseconds word is the one refused. CellGov refuses a write the page
//! refuses but does not return the error: the call returns success, and
//! the words in front of the refused one do not land either.

use cellgov_mem::{GuestMemory, PageSize, Region};
use cellgov_ps3_abi::lv2::errno::CELL_EFAULT;
use cellgov_ps3_abi::lv2::syscall as sc;

use crate::span_harness::{addi, call, exit, li, payload, run_in, stw, word, OUT};

/// The done marker, "TMRO".
const DONE: u32 = 0x544D_524F;
/// The probe's fill of a writable output word before a call.
const FILL: u32 = 0xEEEE_EEEE;

/// Where the program stores the return code of call `i`.
const RC: u64 = OUT + 0x10;
/// The two writable output words, one per call.
const RW: [u64; 2] = [OUT + 0x40, OUT + 0x50];

/// The program: call A puts the seconds in the read-only word at `ro[0]`
/// and the nanoseconds in `RW[0]`, call B the seconds in `RW[1]` and the
/// nanoseconds in `ro[1]`.
fn program(ro: [u32; 2]) -> Vec<u32> {
    let mut p = Vec::new();
    word(&mut p, 20, ro[0]);
    word(&mut p, 21, ro[1]);
    p.push(li(22, RW[0] as i16));
    p.push(li(23, RW[1] as i16));
    word(&mut p, 6, FILL);
    for at in RW {
        p.push(stw(6, at as i16, 0));
        p.push(stw(6, at as i16 + 4, 0));
    }
    let a = [addi(3, 20, 0), addi(4, 22, 0)];
    call(&mut p, sc::TIME_GET_CURRENT_TIME, &a, 24);
    p.push(stw(24, RC as i16, 0));
    let b = [addi(3, 23, 0), addi(4, 21, 0)];
    call(&mut p, sc::TIME_GET_CURRENT_TIME, &b, 25);
    p.push(stw(25, RC as i16 + 4, 0));
    exit(&mut p);
    p
}

/// The words CellGov holds after the run: the two return codes, then the
/// two words of each output. With `protected`, the page that holds `ro`
/// is read-only.
fn run(ro: [u32; 2], protected: bool) -> ([u32; 2], [u32; 4], Option<String>) {
    let page = u64::from(ro[0] & !0xFFFF);
    let mut memory = GuestMemory::from_regions(vec![
        Region::new(0, 0x2_0000, "flat", PageSize::Page64K),
        Region::new(page, 0x1_0000, "rodata", PageSize::Page64K),
    ])
    .expect("the regions tile");
    for (at, value) in [(ro[0], 0x5EED_0001u32), (ro[1], 0x5EED_0002)] {
        for (offset, word) in [(0, value), (4, 1 + (value & 3))] {
            let range =
                cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(u64::from(at) + offset), 4)
                    .expect("range");
            memory
                .apply_commit(range, &word.to_be_bytes())
                .expect("the loader writes the word");
        }
    }
    if protected {
        memory.declare_read_only(page, 0x1_0000);
        memory.protect_read_only();
    }
    let ran = run_in(memory, &program(ro));
    let read = |at: u64| {
        let range = cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(at), 4).expect("range");
        let bytes = ran.rt.memory().read(range).expect("backed");
        u32::from_be_bytes(bytes[..].try_into().expect("4 bytes"))
    };
    let rcs = [read(RC), read(RC + 4)];
    let words = [read(RW[0]), read(RW[0] + 4), read(RW[1]), read(RW[1] + 4)];
    (
        rcs,
        words,
        ran.rt
            .lv2_host()
            .observability()
            .first_invariant_break_line(),
    )
}

#[test]
fn a_time_query_with_an_output_in_read_only_data_returns_efault_on_the_console_but_success_in_cellgov(
) {
    let console = payload("lv2_time_out_read_only", 16);
    assert_eq!(console[0], DONE);
    // Calls A and B each end in EFAULT.
    assert_eq!(console[2..4], [CELL_EFAULT.code; 2]);
    // The read-only words kept their value.
    assert_eq!(console[4..6], [0x5EED_0001, 0x1]);
    assert_eq!(console[8..10], [0x5EED_0002, 0x2]);
    // Call A fails at the seconds word, so the nanoseconds word keeps its
    // fill. Call B writes the seconds word, then fails at the
    // nanoseconds word.
    assert_eq!(console[6..8], [FILL; 2]);
    assert_eq!(console[10], 0, "the seconds' high word");
    assert_ne!(console[11], FILL, "the seconds landed");
    assert_ne!(console[11], 0);

    let ro = [console[12], console[13]];
    // The control: the same calls into a page that takes writes succeed
    // and write both words of each output.
    let (rcs, words, break_line) = run(ro, false);
    assert_eq!(rcs, [0, 0]);
    assert!(
        words.iter().all(|&w| w != FILL),
        "every output word landed: {words:x?}"
    );
    assert!(break_line.is_none());

    let (rcs, words, break_line) = run(ro, true);
    // The known defect: CellGov returns success, and no word of the
    // refused call lands.
    assert_eq!(
        (rcs, words),
        ([0, 0], [FILL, FILL, FILL, FILL]),
        "the known defect changed: assert the console's EFAULT and the \
         seconds word of call B"
    );
    assert!(break_line.is_some(), "the host logs the refused write");
}
