//! Checks the `ppu_issue_store_queue_full` console capture for the effect
//! of filling the store queue before a load.

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_beside_for, tick_per, Replay, Seed, Sibling, ONE_LINE,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

const PROBE: &str = "ppu_issue_store_queue_full";

const LOOP_COUNT: usize = 21;

/// log2 of each loop's iterations on the console, from the probe's
/// header.
const ITERATIONS_LOG2: u32 = 16;

/// The payload's word 44 when the probe wrote every word.
const DONE: u64 = 0x5053_5146;

const REPS: u64 = 11;

fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * (2 * LOOP_COUNT + 3));
    let words: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(
        words[2 * LOOP_COUNT + 2],
        DONE,
        "the probe wrote every word"
    );
    assert_eq!(words[2 * LOOP_COUNT + 1], REPS, "the runs a loop");
    words
}

/// Fastest and slowest console runs, in core cycles per iteration.
fn console_cycles(words: &[u64], k: usize) -> (f64, f64) {
    let per = |w: u64| (w * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64;
    (per(words[2 * k]), per(words[2 * k + 1]))
}

const STMW_R0: u32 = 0xbc07_0000;
const STMW_R28: u32 = 0xbf87_0000;
const STMW_R24: u32 = 0xbf07_0000;
/// `std r9,0(r7)`: the store of the chained doubleword to line A.
const STD_A: u32 = 0xf927_0000;
const STD_R10: u32 = 0xf947_0000;
const LD_A: u32 = 0xe927_0000;
/// `ld r9,1408(r7)`: line H, which no store writes.
const LD_H: u32 = 0xe927_0580;

const fn body<const N: usize>(lead: u32, op: u32, first: u32, step: u32, load: u32) -> [u32; N] {
    let mut words = [0; N];
    let mut i = 0;
    if lead != 0 {
        words[0] = lead;
        i = 1;
    }
    let mut n = 0;
    while i < N - 2 {
        words[i] = op | (first + step * n);
        n += 1;
        i += 1;
    }
    words[N - 2] = load;
    words[N - 1] = 0x4200_0000 | (0x1_0000 - 4 * (N as u32 - 1));
    words
}

const fn stmw_lines<const N: usize>(load: u32) -> [u32; N] {
    body(0, STMW_R0, 0, 128, load)
}

const fn after_std_a<const N: usize>(op: u32, step: u32, load: u32) -> [u32; N] {
    body(STD_A, op, 128, step, load)
}

const LOOP_0: [u32; 3] = stmw_lines(LD_A);
const LOOP_1: [u32; 4] = stmw_lines(LD_A);
const LOOP_2: [u32; 5] = stmw_lines(LD_A);
const LOOP_3: [u32; 6] = stmw_lines(LD_A);
const LOOP_4: [u32; 8] = stmw_lines(LD_A);
const LOOP_5: [u32; 3] = stmw_lines(LD_H);
const LOOP_6: [u32; 4] = stmw_lines(LD_H);
const LOOP_7: [u32; 5] = stmw_lines(LD_H);
const LOOP_8: [u32; 6] = stmw_lines(LD_H);
const LOOP_9: [u32; 8] = stmw_lines(LD_H);
const LOOP_10: [u32; 10] = after_std_a(STD_R10, 16, LD_A);
const LOOP_11: [u32; 18] = after_std_a(STD_R10, 16, LD_A);
const LOOP_12: [u32; 19] = after_std_a(STD_R10, 16, LD_A);
const LOOP_13: [u32; 26] = after_std_a(STD_R10, 16, LD_A);
const LOOP_14: [u32; 34] = after_std_a(STD_R10, 16, LD_A);
const LOOP_15: [u32; 18] = after_std_a(STD_R10, 16, LD_H);
const LOOP_16: [u32; 34] = after_std_a(STD_R10, 16, LD_H);
const LOOP_17: [u32; 18] = after_std_a(STMW_R28, 16, LD_A);
const LOOP_18: [u32; 19] = after_std_a(STMW_R28, 16, LD_A);
const LOOP_19: [u32; 11] = after_std_a(STMW_R24, 32, LD_A);
const LOOP_20: [u32; 11] = after_std_a(STMW_R24, 32, LD_H);

/// Loop bodies in console payload order. Register r7 holds line A.
const LOOPS: [&[u32]; LOOP_COUNT] = [
    &LOOP_0, &LOOP_1, &LOOP_2, &LOOP_3, &LOOP_4, &LOOP_5, &LOOP_6, &LOOP_7, &LOOP_8, &LOOP_9,
    &LOOP_10, &LOOP_11, &LOOP_12, &LOOP_13, &LOOP_14, &LOOP_15, &LOOP_16, &LOOP_17, &LOOP_18,
    &LOOP_19, &LOOP_20,
];

const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// At 16 iterations, each replay gives the same cycle count as at 512.
/// Eight iterations are too few for loop 12, and 512 exceeds the test budget.
const REPLAY_ITERATIONS: u64 = 16;

fn cellgov_loop_cycles(k: usize) -> f64 {
    let r = Replay {
        loop_index: k,
        words: LOOPS[k],
        seeds: &[Seed::Gpr(7, ONE_LINE)],
    };
    replay_beside_for(&r, 0, &ALONE, REPLAY_ITERATIONS).expect("the loop replays")
}

fn cellgov_cycles() -> Vec<f64> {
    (0..LOOP_COUNT).map(cellgov_loop_cycles).collect()
}

/// Signed residual bounds from the fastest console run, in cycles per iteration.
/// Negative bounds are below the console window, and positive bounds are above it.
///
/// - Loop 9 uses six 32-word `stmw` instructions. The console takes about
///   73 cycles per store. The model takes 76 cycles with the hold from the
///   `ppu_issue_stmw_words` capture.
/// - Loops 13, 14 and 16 exceed the 16-entry queue. The console takes about
///   13 cycles per extra store. The model drains at about 3 cycles per store.
/// - Loops 3, 5, 10, 17 and 18 are 0.5% to 2.5% below the fastest console run.
const RESIDUALS: [(usize, f64); 9] = [
    (3, -7.0),
    (5, -0.5),
    (9, 18.0),
    (10, -2.0),
    (13, -76.0),
    (14, -160.0),
    (16, -160.0),
    (17, -8.0),
    (18, -6.0),
];

#[test]
fn the_issue_model_times_each_store_queue_full_loop_within_the_console_s_spread() {
    let w = console_words();
    let cycles = cellgov_cycles();
    assert_eq!(cycles.len(), LOOPS.len());
    let rows: Vec<_> = cycles
        .iter()
        .enumerate()
        .map(|(k, &cellgov)| {
            let (fastest, slowest) = console_cycles(&w, k);
            (
                k,
                cellgov,
                fastest,
                slowest - fastest,
                tick_per((1u64 << ITERATIONS_LOG2) as f64),
            )
        })
        .collect();
    assert_within_spread_or_residual(&rows, &RESIDUALS);
}

#[test]
fn a_load_of_the_first_store_s_bytes_after_a_full_queue_still_waits_for_it() {
    let w = console_words();
    // Loop 11 runs 16 stores before the load of line A, loop 12 runs 17.
    let (fastest_16, _) = console_cycles(&w, 11);
    let (fastest_17, _) = console_cycles(&w, 12);
    assert!(
        fastest_17 >= fastest_16,
        "the console's load waits for its store past a full queue: \
         {fastest_16:.3} with 16 stores, {fastest_17:.3} with 17",
    );
    let (cellgov_16, cellgov_17) = (cellgov_loop_cycles(11), cellgov_loop_cycles(12));
    assert!(
        cellgov_17 >= cellgov_16,
        "the load of the first store's bytes waits for nothing once a 17th \
         store follows it: CellGov {cellgov_16:.3} with 16 stores, {cellgov_17:.3} \
         with 17; the console {fastest_16:.3} and {fastest_17:.3}",
    );
}
