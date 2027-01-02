//! Replays the `ppu_issue_touch_again` capture for repeated cache touches during a chase.
//! On the console, a second touch can free the load after a sweep through the same L1 set; CellGov does not model this case.

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_hit_count::{H, HIT, HIT_LOADS, HIT_SET};
use crate::console_ppu_issue_touch_set_pressure::{
    looped, CONFLICT, DCBT_R10, GROUP_BITS, IN_BUFFER, IN_GROUP, LD, MEM_RING, NEXT_IN_SET,
    SET_BITS,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

const PROBE: &str = "ppu_issue_touch_again";

const LOOPS: usize = 63;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_5441;

const REPS: u64 = 9;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `dcbt 0, r4`: the line the next load reads.
const T: u32 = 0x7c00_222c;
const NOP: u32 = 0x6000_0000;
/// `add r10, r10, r19`: the revisit buffer's line in r4's L1 set.
const IN_REVISIT: u32 = 0x7d4a_9a14;
const PLUS_64K: u32 = 0x3d4a_0001;
/// `addi r10, r10, -8192`: the line before in the same L1 set.
const LESS_8K: u32 = 0x394a_e000;

const REVISIT: u64 = 0xa0_0000;

const SEEDS: &[Seed] = &[
    Seed::Ring(4, MEM_RING, 8 * 1024 * 1024, false),
    Seed::Gpr(19, REVISIT),
    Seed::Gpr(20, CONFLICT),
    Seed::Gpr(21, HIT),
    Seed::Gpr(23, 8192),
    Seed::Gpr(24, 16384),
    Seed::Gpr(25, 24576),
];

fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * (2 * LOOPS + 4));
    let words: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(words[2 * LOOPS + 3], DONE, "the probe wrote every word");
    assert_eq!(
        (words[2 * LOOPS + 1], words[2 * LOOPS + 2]),
        (REPS, u64::from(ITERATIONS_LOG2))
    );
    words
}

/// Fastest console run in core cycles per load.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// Console spread in core cycles per load.
fn console_spread(words: &[u64], k: usize) -> f64 {
    ((words[2 * k + 1] - words[2 * k]) * PPU_CYCLES_PER_TB_TICK) as f64
        / (1u64 << ITERATIONS_LOG2) as f64
}

fn more(n: usize) -> Vec<u32> {
    (0..n).flat_map(|_| [DCBT_R10, NEXT_IN_SET]).collect()
}

fn same(n: usize) -> Vec<u32> {
    [vec![SET_BITS, GROUP_BITS, IN_GROUP, IN_BUFFER], more(n)].concat()
}

fn revisit(k: usize) -> Vec<u32> {
    [vec![SET_BITS, IN_REVISIT], more(k)].concat()
}

fn revisit_reversed() -> Vec<u32> {
    let mut w = vec![SET_BITS, IN_REVISIT, PLUS_64K];
    for _ in 0..8 {
        w.extend([LESS_8K, DCBT_R10]);
    }
    w
}

fn hits(ks: &[usize]) -> Vec<u32> {
    ks.iter().map(|&k| H[k]).collect()
}

/// Loads four hit-buffer lines in r4's L1 set and uses dependent adds to
/// wait for them.
fn hit_loads() -> Vec<u32> {
    [&HIT_SET[..], &HIT_LOADS].concat()
}

fn last(again: bool) -> u32 {
    if again {
        T
    } else {
        NOP
    }
}

/// Loop bodies in console payload order.
fn body(k: usize) -> Vec<u32> {
    let end = |again| vec![last(again), LD];
    match k {
        0..=17 => [vec![T], same(k % 9), end(k >= 9)].concat(),
        18..=20 => {
            let (n, m) = [(2, 2), (3, 3), (5, 1)][k - 18];
            [vec![T], same(n), vec![T], more(m), end(false)].concat()
        }
        21..=30 => {
            let n = [0, 3, 5, 6, 7][(k - 21) % 5];
            [hit_loads(), vec![T], same(n), end(k >= 26)].concat()
        }
        31..=36 => {
            let (ks, n): (&[usize], usize) = match (k - 31) / 2 {
                0 => (&[3], 5),
                1 => (&[3], 6),
                _ => (&[3, 2, 1], 3),
            };
            [
                hit_loads(),
                vec![T],
                hits(ks),
                same(n),
                end((k - 31) % 2 == 1),
            ]
            .concat()
        }
        37 | 38 => [vec![T], revisit(8), end(k == 38)].concat(),
        39 => [revisit(8), vec![LD]].concat(),
        40 => [vec![T], same(0), end(false)].concat(),
        41..=45 => {
            let (j, again) = if k == 41 { (0, false) } else { (k - 42, true) };
            [hit_loads(), vec![T], same(3), hits(&[j]), end(again)].concat()
        }
        46 | 47 => [hit_loads(), vec![T], hits(&[0]), same(3), end(k == 47)].concat(),
        48 | 49 => [
            hit_loads(),
            vec![T],
            same(3),
            hits(&[0, 1, 2]),
            end(k == 49),
        ]
        .concat(),
        50 => [hit_loads(), vec![T], same(3), hits(&[0, 1, 2, 3]), vec![LD]].concat(),
        51..=58 => [vec![T], revisit(4 + (k - 51) / 2), end((k - 51) % 2 == 1)].concat(),
        59 => [vec![T], revisit(4), vec![T], more(4), end(false)].concat(),
        60 | 61 => [vec![T], revisit_reversed(), end(k == 61)].concat(),
        _ => [revisit(6), vec![LD]].concat(),
    }
}

fn cellgov_cycles(k: usize) -> f64 {
    let r = Replay {
        loop_index: k,
        words: looped(&body(k)),
        seeds: SEEDS,
    };
    replay(&r, 0).expect("the loop replays")
}

/// Allowed time above the control when the load is free of later reloads.
/// The margin is about one reload of an L2-held line.
const FREED_MARGIN: f64 = 48.0;

/// Cases, control loops and expected load outcomes. The load is free at
/// eight counted touches. Only L1 misses in the same set and touches of
/// the loaded line count.
///
/// Loops 9, 17 and 26 are left out. Loops 9 and 26 have no touch of the set
/// between the two touches of the line. Loop 17 has 10 counted touches, but
/// its fastest console run is more than [`FREED_MARGIN`] above loop 0.
const COUNTED: [(usize, usize, bool); 13] = [
    (12, 0, false),
    (13, 0, false),
    (14, 0, false),
    (15, 0, true),
    (18, 0, false),
    (19, 0, true),
    (20, 0, true),
    (28, 21, false),
    (29, 21, true),
    (30, 21, true),
    (32, 21, false),
    (34, 21, true),
    (49, 21, false),
];

#[test]
fn a_second_touch_frees_the_load_once_it_brings_the_counted_touches_of_the_set_to_eight() {
    let w = console_words();
    for (k, base, freed) in COUNTED {
        for (who, cycles, alone) in [
            ("CellGov", cellgov_cycles(k), cellgov_cycles(base)),
            ("console", console_cycles(&w, k), console_cycles(&w, base)),
        ] {
            assert_eq!(
                cycles <= alone + FREED_MARGIN,
                freed,
                "{who}: loop {k} takes {cycles:.2} cycles a load against {alone:.2} in loop \
                 {base}",
            );
        }
    }
}

const AGAIN: [usize; 26] = [
    9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 26, 27, 28, 29, 30, 32, 34, 36, 42, 43, 44, 45,
    47, 49,
];

/// Signed residual bounds in cycles per load.
///
/// - Loop 9: the model's ERAT-held trip is 3 cycles faster than the console.
/// - Loops 13 and 14: the load waits less after 6 or 7 counted touches.
/// - Loops 15 to 17: this capture is 12 to 60 cycles slower than two earlier runs.
/// - Loops 26 to 34: the load is 0.4% to 4% faster in CellGov.
const RESIDUALS: [(usize, f64); 12] = [
    (9, -5.0),
    (13, -30.0),
    (14, -55.0),
    (15, -20.0),
    (16, -30.0),
    (17, -70.0),
    (26, -30.0),
    (28, -45.0),
    (29, -15.0),
    (30, -10.0),
    (32, -35.0),
    (34, -15.0),
];

#[test]
fn a_load_after_a_second_touch_of_its_line_replays_within_the_spread_or_its_named_residual() {
    let w = console_words();
    let tick = tick_per((1u64 << ITERATIONS_LOG2) as f64);
    let rows: Vec<SpreadRow> = AGAIN
        .iter()
        .map(|&k| {
            (
                k,
                cellgov_cycles(k),
                console_cycles(&w, k),
                console_spread(&w, k),
                tick,
            )
        })
        .collect();
    assert_within_spread_or_residual(&rows, &RESIDUALS);
}

/// The loops that touch the eight revisited lines of the set and end in
/// a second touch: forward, reversed, and split by the second touch.
const REVISITED_AGAIN: [usize; 3] = [38, 59, 61];

/// The loops with the same touches and no second touch.
const REVISITED: [usize; 2] = [37, 60];

/// Minimum relative reduction in console load time with a second touch.
const REVISITED_SAVED: f64 = 0.2;

#[test]
fn a_second_touch_after_eight_revisited_lines_frees_the_console_load_and_not_cellgovs() {
    let w = console_words();
    let slowest_again = REVISITED_AGAIN
        .iter()
        .map(|&k| console_cycles(&w, k))
        .fold(0.0, f64::max);
    let fastest_without = REVISITED
        .iter()
        .map(|&k| console_cycles(&w, k))
        .fold(f64::MAX, f64::min);
    assert!(
        slowest_again <= fastest_without * (1.0 - REVISITED_SAVED),
        "console: a second touch takes up to {slowest_again:.2} cycles a load, \
         against {fastest_without:.2} without it",
    );
    let without = cellgov_cycles(REVISITED[0]);
    for k in REVISITED_AGAIN {
        let again = cellgov_cycles(k);
        assert_eq!(
            again, without,
            "CellGov: loop {k} now differs from the loop with no second touch; \
             assert it against the console",
        );
    }
}
