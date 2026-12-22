//! Checks the `ppu_issue_store_miss_machines` and
//! `ppu_issue_store_hit_machines` console captures for L2 request waits.
//! The hit and miss cases flush equal numbers of lines. In the hit cases,
//! the flushed lines are outside the store targets.
//!
//! The L2 has six read-and-claim machines. Store misses and the hit loops'
//! flushes use the same machines. A `sync` waits for each machine's last
//! task. The L2 store queue sends one request at a time. A miss takes
//! longer if all six machines are busy. The paired comparison subtracts
//! the hit loop's time, including its flushes, from the miss loop's time.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::{
    PPU_CYCLES_PER_TB_TICK, PPU_L2_RC_MACHINES, PPU_STORE_MISS_FETCH_CYCLES,
};

const MISS: &str = "ppu_issue_store_miss_machines";
const HIT: &str = "ppu_issue_store_hit_machines";

/// The payload's words of each probe.
const MISS_WORDS: usize = 34;
const HIT_WORDS: usize = 26;

/// The payload's last word when the probe wrote every word.
const MISS_DONE: u64 = 0x5053_4D4D;
const HIT_DONE: u64 = 0x5053_4D48;

const X: u64 = 0x8000;
const FLUSH: u64 = X + 0x8000;

/// The second line of a pair that shares X's L2 congruence class, and the
/// one that does not.
const SAME_CLASS: u64 = X + 0x1_0000;
const OTHER_CLASS: u64 = X + 0x1_0080;

const V: u64 = 0x5354_4F52;

const LWSYNC: u32 = 0x7C20_04AC;
const SYNC: u32 = 0x7C00_04AC;

const CHAIN: usize = 256;

/// The lengths of the runs, each with an `lwsync` and a `sync`.
const RUNS: [usize; 5] = [1, 6, 7, 12, 13];

#[derive(Clone, Copy)]
enum Stores {
    Run(usize, u64),
    Pair(u64),
}

/// Miss cases in console payload order.
fn miss_cases() -> Vec<(Stores, u32)> {
    let mut cases = Vec::new();
    for n in RUNS {
        cases.extend([(Stores::Run(n, X), LWSYNC), (Stores::Run(n, X), SYNC)]);
    }
    cases.extend([
        (Stores::Pair(SAME_CLASS), SYNC),
        (Stores::Pair(OTHER_CLASS), SYNC),
        (Stores::Pair(SAME_CLASS), LWSYNC),
        (Stores::Pair(OTHER_CLASS), LWSYNC),
    ]);
    cases
}

/// Hit cases in console payload order.
fn hit_cases() -> Vec<(Stores, u32)> {
    let mut cases = Vec::new();
    for n in RUNS {
        cases.extend([
            (Stores::Run(n, FLUSH), LWSYNC),
            (Stores::Run(n, FLUSH), SYNC),
        ]);
    }
    cases
}

/// Reconstructs the loop from the built probe image.
fn body(stores: Stores, barrier: u32) -> Vec<u32> {
    let mut words = Vec::new();
    match stores {
        Stores::Run(n, _) => {
            words.push(0x7CA6_2B78);
            for _ in 0..n {
                words.extend([0x7C00_30AC, 0x38C6_0080]);
            }
            words.push(SYNC);
            words.extend((0..n as u32).map(|i| 0x9103_0000 | (i * 128)));
        }
        Stores::Pair(_) => {
            words.extend([0x7C00_18AC, 0x7C00_20AC, SYNC, 0x9103_0000, 0x9104_0000]);
        }
    }
    words.push(barrier);
    words.extend(std::iter::repeat_n(0x3929_0001u32, CHAIN));
    let back = 4 * words.len() as i32;
    words.push(0x4200_0000 | (back.wrapping_neg() as u32 & 0xFFFC));
    words
}

fn case(cases: &[(Stores, u32)], c: usize) -> Replay {
    let (stores, barrier) = cases[c];
    let mut seeds = vec![Seed::Gpr(3, X), Seed::Gpr(8, V)];
    match stores {
        Stores::Run(_, flush) => seeds.push(Seed::Gpr(5, flush)),
        Stores::Pair(y) => seeds.push(Seed::Gpr(4, y)),
    }
    seeds.push(Seed::Ring(30, 0x2_0000, 0x1000, false));
    Replay {
        loop_index: c,
        words: Box::leak(body(stores, barrier).into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// Fastest console run per case, in cycles per iteration.
fn console_of(probe: &str, words: usize, done: u64, cases: usize) -> Vec<f64> {
    let path = cellgov_micro_suite::required_capture!(probe, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 4 * words);
    let word = |i: usize| {
        u64::from(u32::from_be_bytes(
            p[4 * i..4 * i + 4].try_into().expect("4"),
        ))
    };
    assert_eq!(word(2), CHAIN as u64, "the probe's chain");
    assert_eq!(word(words - 2), 1, "every stored word held");
    assert_eq!(word(words - 1), done, "the probe wrote every word");
    let iterations = word(1);
    (0..cases)
        .map(|c| (word(4 + 2 * c) * PPU_CYCLES_PER_TB_TICK) as f64 / iterations as f64)
        .collect()
}

const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// Iterations per replay phase. The warmup and timed phases are equal.
const LOOPS: u64 = 8;

fn replays(cases: &[(Stores, u32)]) -> Vec<f64> {
    (0..cases.len())
        .map(|c| {
            replay_beside_for(&case(cases, c), 0, &ALONE, LOOPS)
                .unwrap_or_else(|| panic!("case {c} faults"))
        })
        .collect()
}

/// CellGov timing in miss-then-hit order.
fn cellgov() -> Vec<f64> {
    [replays(&miss_cases()), replays(&hit_cases())].concat()
}

/// Console timing in miss-then-hit order.
fn console() -> Vec<f64> {
    let miss_loops = miss_cases().len();
    let hit_loops = hit_cases().len();
    [
        console_of(MISS, MISS_WORDS, MISS_DONE, miss_loops),
        console_of(HIT, HIT_WORDS, HIT_DONE, hit_loops),
    ]
    .concat()
}

/// Index of miss case `c` in the combined timing array.
const fn miss_loop(c: usize) -> usize {
    c
}
/// Index of hit case `c` in the combined timing array.
const fn hit_loop(c: usize) -> usize {
    MISS_LOOPS + c
}

const MISS_LOOPS: usize = 14;

/// Extra cycles per iteration from store misses in `sync` run `r`.
fn miss_cost(cycles: &[f64], r: usize) -> f64 {
    cycles[miss_loop(2 * r + 1)] - cycles[hit_loop(2 * r + 1)]
}

/// Change in miss cost between two indices of [`RUNS`].
fn step(cycles: &[f64], from: usize, to: usize) -> f64 {
    miss_cost(cycles, to) - miss_cost(cycles, from)
}

/// Extra `sync` cycles when both stores use one L2 congruence class.
fn same_class_cost(cycles: &[f64]) -> f64 {
    cycles[miss_loop(10)] - cycles[miss_loop(11)]
}

/// Runs just before and at the seventh and thirteenth lines, where the
/// read-and-claim machines start a new round.
const FIRST: usize = 1;
const SEVENTH: usize = 2;
const TWELFTH: usize = 3;
const THIRTEENTH: usize = 4;

#[test]
fn a_run_of_store_misses_waits_one_more_fetch_for_each_six_lines() {
    assert_eq!(RUNS[FIRST], PPU_L2_RC_MACHINES);
    assert_eq!(RUNS[SEVENTH], PPU_L2_RC_MACHINES + 1);
    assert_eq!(RUNS[TWELFTH], 2 * PPU_L2_RC_MACHINES);
    assert_eq!(RUNS[THIRTEENTH], 2 * PPU_L2_RC_MACHINES + 1);
    let fetch = PPU_STORE_MISS_FETCH_CYCLES as f64;
    for (who, cycles) in [("console", console()), ("CellGov", cellgov())] {
        for (from, to) in [(FIRST, SEVENTH), (TWELFTH, THIRTEENTH)] {
            let more = step(&cycles, from, to);
            assert!(
                more > fetch / 2.0,
                "{who}: the {}th line adds {more:.0} cycles to a sync",
                RUNS[to],
            );
        }
        for (from, to) in [(0, FIRST), (SEVENTH, TWELFTH)] {
            let more = step(&cycles, from, to);
            assert!(
                more < fetch / 4.0,
                "{who}: the {}th line adds {more:.0} cycles to a sync after the {}th",
                RUNS[to],
                RUNS[from],
            );
        }
    }
}

/// Allowed relative difference from the console step.
const STEP_BAND: f64 = 0.15;

#[test]
fn the_seventh_and_the_thirteenth_store_miss_take_the_cycles_the_console_adds() {
    let (console, cellgov) = (console(), cellgov());
    for (from, to) in [(FIRST, SEVENTH), (TWELFTH, THIRTEENTH)] {
        let (run, model) = (step(&console, from, to), step(&cellgov, from, to));
        assert!(
            (model - run).abs() <= STEP_BAND * run,
            "the {}th line adds {model:.0} cycles to a sync in CellGov, {run:.0} on the console",
            RUNS[to],
        );
    }
}

#[test]
fn two_store_misses_in_one_congruence_class_wait_for_a_second_fetch() {
    let fetch = PPU_STORE_MISS_FETCH_CYCLES as f64;
    let (console, cellgov) = (same_class_cost(&console()), same_class_cost(&cellgov()));
    assert!(
        console > fetch / 2.0,
        "the console: a second line in the class adds {console:.0} cycles to a sync"
    );
    assert!(
        (cellgov - console).abs() <= STEP_BAND * console,
        "a second line in the class adds {cellgov:.0} cycles to a sync in CellGov, \
         {console:.0} on the console"
    );
}

/// Allowed relative difference from the console timing.
const BAND: f64 = 0.20;

#[test]
fn each_loop_comes_within_the_band_of_the_console() {
    let (console, cellgov) = (console(), cellgov());
    assert_eq!(
        console.len(),
        MISS_LOOPS + hit_cases().len(),
        "every loop of both probes"
    );
    assert_eq!(cellgov.len(), console.len(), "one CellGov time a loop");
    assert_loops_within_band(0..console.len(), BAND, |k| cellgov[k], |k| console[k]);
}
