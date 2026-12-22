//! Checks the `ppu_issue_store_queue_drain` console capture for the effects
//! of store placement and spacing on queue drain.

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_beside_for, tick_per, Replay, Seed, Sibling, ONE_LINE,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

const PROBE: &str = "ppu_issue_store_queue_drain";

const LOOP_COUNT: usize = 17;

/// log2 of each loop's iterations on the console, from the probe's
/// header.
const ITERATIONS_LOG2: u32 = 15;

/// The payload's word 36 when the probe wrote every word.
const DONE: u64 = 0x5053_5144;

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

/// `std r9,0(r7)`: the store of the chained doubleword to line A.
const STD_A: u32 = 0xf927_0000;
const STD_R10: u32 = 0xf947_0000;
/// `ld r9,4224(r7)`: line H, which no store writes.
const LD_H: u32 = 0xe927_1080;
const ADDI: [u32; 3] = [0x3a10_0001, 0x3a31_0001, 0x3a52_0001];

#[derive(Clone, Copy)]
enum Place {
    /// One to each 16-byte block from offset 128.
    Blocks,
    /// The 15 blocks from offset 128, then the first of them again and
    /// the same 15 blocks once more.
    Twice,
    /// Two to each 16-byte block from offset 128.
    Doublewords,
    /// One to each 128-byte line from offset 128.
    Lines,
}

const fn offset(place: Place, i: u32) -> u32 {
    match place {
        Place::Blocks => 128 + 16 * i,
        Place::Twice if i < 15 => 128 + 16 * i,
        Place::Twice if i == 15 => 128,
        Place::Twice => 128 + 16 * (i - 16),
        Place::Doublewords => 128 + 8 * i,
        Place::Lines => 128 * (i + 1),
    }
}

const fn body<const N: usize>(place: Place, pad: usize) -> [u32; N] {
    let mut words = [0; N];
    let mut i = 0;
    let mut store = 0;
    while i < N - 2 {
        let at = i % (pad + 1);
        words[i] = if at != 0 {
            ADDI[at - 1]
        } else if i == 0 {
            STD_A
        } else {
            store += 1;
            STD_R10 | offset(place, store - 1)
        };
        i += 1;
    }
    words[N - 2] = LD_H;
    words[N - 1] = 0x4200_0000 | (0x1_0000 - 4 * (N as u32 - 1));
    words
}

const fn addi_only<const N: usize>() -> [u32; N] {
    let mut words = [0; N];
    let mut i = 0;
    while i < N - 1 {
        words[i] = ADDI[i % 3];
        i += 1;
    }
    words[N - 1] = 0x4200_0000 | (0x1_0000 - 4 * (N as u32 - 1));
    words
}

const LOOP_0: [u32; 18] = body(Place::Blocks, 0);
const LOOP_1: [u32; 20] = body(Place::Blocks, 0);
const LOOP_2: [u32; 22] = body(Place::Blocks, 0);
const LOOP_3: [u32; 24] = body(Place::Blocks, 0);
const LOOP_4: [u32; 26] = body(Place::Blocks, 0);
const LOOP_5: [u32; 28] = body(Place::Blocks, 0);
const LOOP_6: [u32; 30] = body(Place::Blocks, 0);
const LOOP_7: [u32; 32] = body(Place::Blocks, 0);
const LOOP_8: [u32; 34] = body(Place::Blocks, 0);
const LOOP_9: [u32; 66] = body(Place::Blocks, 0);
const LOOP_10: [u32; 34] = body(Place::Twice, 0);
const LOOP_11: [u32; 34] = body(Place::Doublewords, 0);
const LOOP_12: [u32; 34] = body(Place::Lines, 0);
const LOOP_13: [u32; 66] = body(Place::Blocks, 1);
const LOOP_14: [u32; 130] = body(Place::Blocks, 3);
const LOOP_15: [u32; 66] = body(Place::Blocks, 3);
const LOOP_16: [u32; 97] = addi_only();

/// Loop bodies in console payload order. Register r7 holds line A.
const LOOPS: [&[u32]; LOOP_COUNT] = [
    &LOOP_0, &LOOP_1, &LOOP_2, &LOOP_3, &LOOP_4, &LOOP_5, &LOOP_6, &LOOP_7, &LOOP_8, &LOOP_9,
    &LOOP_10, &LOOP_11, &LOOP_12, &LOOP_13, &LOOP_14, &LOOP_15, &LOOP_16,
];

const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// Each replay phase uses 128 iterations. Loop 7 needs more than 32 to
/// settle. Using 512 gives the same cycles and exceeds the test budget.
const REPLAY_ITERATIONS: u64 = 128;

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
/// - Loops 2 to 9 and 12 to 14 exceed the queue capacity. The console then
///   takes about 8 cycles per store, or 14 for stores to separate lines.
///   The model drains a full queue at about 3 cycles per store.
/// - In loop 11, the model gathers each pair into one entry. The console
///   takes 37 cycles more than the model.
/// - Loops 0, 1, 10 and 16 are 1% to 22% below the fastest console run.
const RESIDUALS: [(usize, f64); 16] = [
    (0, -1.0),
    (1, -16.0),
    (2, -20.0),
    (3, -67.0),
    (4, -77.0),
    (5, -143.0),
    (6, -154.0),
    (7, -151.0),
    (8, -156.0),
    (9, -309.0),
    (10, -6.0),
    (11, -38.0),
    (12, -354.0),
    (13, -156.0),
    (14, -124.0),
    (16, -2.0),
];

#[test]
fn the_issue_model_times_each_store_queue_drain_loop_within_the_console_s_spread() {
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
fn stores_two_to_a_block_cost_less_than_stores_one_to_a_block() {
    let w = console_words();
    // Loop 11 runs 32 stores two to a block, loop 8 one to a block.
    let (two, _) = console_cycles(&w, 11);
    let (one, _) = console_cycles(&w, 8);
    assert!(
        two < one,
        "the console gathers: {two:.3} two to a block, {one:.3} one to a block"
    );
    let (two_cellgov, one_cellgov) = (cellgov_loop_cycles(11), cellgov_loop_cycles(8));
    assert!(
        two_cellgov < one_cellgov,
        "CellGov {two_cellgov:.3} two to a block, {one_cellgov:.3} one to a block; the \
         console {two:.3} and {one:.3}",
    );
}
