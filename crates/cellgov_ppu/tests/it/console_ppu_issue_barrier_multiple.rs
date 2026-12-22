//! Checks barrier timing after multiple-word and string stores against `ppu_issue_barrier_multiple`.
//! All stores target one cache line.

use crate::console_ppu_issue_timing::{
    assert_within_band_or_signed_residual, replay, Replay, Seed, ONE_LINE,
};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_STORE_MULTIPLE_EXTRA_CYCLES};

const PROBE: &str = "ppu_issue_barrier_multiple";

/// The loops the probe times.
const LOOPS: usize = 13;

/// The payload's word 28 when the probe wrote every word.
const DONE: u64 = 0x5050_424d;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 16;

/// The console's payload as big-endian words.
fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * (2 * LOOPS + 3));
    let words: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(words[2 * LOOPS + 2], DONE, "the probe wrote every word");
    assert_eq!(
        (words[2 * LOOPS], words[2 * LOOPS + 1]),
        (5, u64::from(ITERATIONS_LOG2))
    );
    words
}

/// Loop `k`'s fastest and slowest runs, in core cycles an iteration.
fn console_cycles(words: &[u64], k: usize) -> (f64, f64) {
    let per = |t: u64| (t * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64;
    (per(words[2 * k]), per(words[2 * k + 1]))
}

/// `std r14, 0(r29)`.
const STD: u32 = 0xf9dd_0000;
/// `std r14, 64(r29)`.
const STD64: u32 = 0xf9dd_0040;
/// `stmw r24, 0(r29)`: 8 words.
const STMW24: u32 = 0xbf1d_0000;
/// `stmw r28, 0(r29)`: 4 words, one 16-byte block.
const STMW28: u32 = 0xbf9d_0000;
/// `stmw r30, 0(r29)`: 2 words.
const STMW30: u32 = 0xbfdd_0000;
/// `stswi r24, r29, 8`.
const STSWI8: u32 = 0x7f1d_45aa;
/// `stswi r24, r29, 32`.
const STSWI32: u32 = 0x7f1d_05aa;
/// `sync`.
const SYNC: u32 = 0x7c00_04ac;
/// `lwsync`.
const LWSYNC: u32 = 0x7c20_04ac;
/// `addi rn, rn, 1` for r3 through r10.
const ADDI8: [u32; 8] = [
    0x3863_0001,
    0x3884_0001,
    0x38a5_0001,
    0x38c6_0001,
    0x38e7_0001,
    0x3908_0001,
    0x3929_0001,
    0x394a_0001,
];

/// Each loop's body before its `bdnz`, in the probe's order.
fn bodies() -> [Vec<u32>; LOOPS] {
    let addi = |n: usize| ADDI8.iter().copied().cycle().take(8 * n);
    [
        vec![STD, LWSYNC],
        vec![STMW24, LWSYNC],
        vec![STMW30, LWSYNC],
        vec![STMW28, LWSYNC],
        [STMW24]
            .into_iter()
            .chain(addi(1))
            .chain([LWSYNC])
            .collect(),
        [STMW24]
            .into_iter()
            .chain(addi(4))
            .chain([LWSYNC])
            .collect(),
        vec![STSWI8, LWSYNC],
        vec![STSWI32, LWSYNC],
        vec![STSWI32, SYNC],
        vec![STMW30, SYNC],
        vec![STMW24, STD64, LWSYNC],
        [STD].into_iter().chain(addi(1)).chain([LWSYNC]).collect(),
        vec![STD, SYNC],
    ]
}

/// CellGov's cycles an iteration for loop `k`.
fn cellgov_cycles(k: usize) -> f64 {
    let mut words = bodies()[k].clone();
    words.push(0x4200_0000 | ((4 * words.len() as u32).wrapping_neg() & 0xfffc));
    let r = Replay {
        loop_index: k,
        words: Box::leak(words.into_boxed_slice()),
        seeds: &[Seed::Gpr(29, ONE_LINE)],
    };
    replay(&r, 0).expect("the loop replays")
}

/// Maximum relative difference from the fastest console run, as in `ppu_issue_barrier_forms`.
const BAND: f64 = 0.06;

/// Signed error bounds relative to the fastest console run. Negative bounds apply when
/// the model uses fewer cycles.
///
/// - In loops 4, 5, and 11, console `addi` overlap the store drain. The model adds their full cost.
/// - In loop 10, the extra `std` costs about 11 cycles on the console and 1 in the model.
/// - Loop 2's fastest time exceeds the 4- and 8-word cases here. The longer `ppu_issue_stmw_barrier_words` capture places it within the model's band.
const RESIDUALS: [(usize, f64); 5] = [(2, -0.09), (4, 0.16), (5, 0.14), (10, -0.10), (11, 0.12)];

#[test]
fn each_barrier_loop_lies_within_the_band_or_its_named_residual() {
    let w = console_words();
    let rows: Vec<(usize, f64, f64)> = (0..LOOPS)
        .map(|k| (k, cellgov_cycles(k), console_cycles(&w, k).0))
        .collect();
    assert_within_band_or_signed_residual(&rows, BAND, &RESIDUALS);
}

/// The probe whose capture has a loop 9 that is this probe's loop 1.
const BARRIER_FORMS: &str = "ppu_issue_barrier_forms";

/// The `stmw r24; lwsync` loop's fastest run in the `ppu_issue_barrier_forms`
/// capture, in core cycles an iteration.
fn barrier_forms_stmw_lwsync() -> f64 {
    let path = cellgov_micro_suite::required_capture!(BARRIER_FORMS, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    let at = 8 * 2 * 9;
    let ticks = u64::from_be_bytes(p[at..at + 8].try_into().expect("8 bytes"));
    (ticks * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

#[test]
fn the_barrier_forms_capture_timed_the_8_word_stmw_lwsync_loop_slower_than_this_one() {
    let words = console_words();
    let there = barrier_forms_stmw_lwsync();
    let here = console_cycles(&words, 1).0;
    let cellgov = cellgov_cycles(1);
    assert!(
        there > here * (1.0 + 2.0 * BAND),
        "the two captures time stmw r24; lwsync at {here:.2} and {there:.2}",
    );
    assert!(
        (cellgov - here).abs() / here <= BAND,
        "CellGov {cellgov:.2}"
    );
    assert!((there - cellgov) / there > BAND, "CellGov {cellgov:.2}");
}

/// The loops of a store string before an `lwsync`: `stswi` of 8 and 32
/// bytes.
const STORE_STRING: [usize; 2] = [6, 7];

#[test]
fn a_store_string_before_a_barrier_takes_no_store_multiple_hold() {
    // An 8-word `stswi` before an `lwsync` costs the console less than an
    // 8-word `stmw`.
    let w = console_words();
    assert!(console_cycles(&w, 7).0 < console_cycles(&w, 1).0);
    assert!(cellgov_cycles(7) < cellgov_cycles(1));
    let hold = f64::from(PPU_STORE_MULTIPLE_EXTRA_CYCLES);
    for k in STORE_STRING {
        let (cellgov, console) = (cellgov_cycles(k), console_cycles(&w, k).0);
        assert!(
            (cellgov - console).abs() < hold / 2.0,
            "loop {k}: CellGov {cellgov:.2}, the console {console:.2}",
        );
    }
}
