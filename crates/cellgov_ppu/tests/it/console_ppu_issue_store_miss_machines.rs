//! CellGov's PPU timing against the `ppu_issue_store_miss_machines` and
//! `ppu_issue_store_hit_machines` console captures. Each loop flushes
//! some lines, stores a word to each of a run of lines, runs one barrier
//! and 256 dependent `addi`. The barrier is an `lwsync` or a `sync`. The
//! stores are a run of one to thirteen consecutive lines or a pair of
//! lines that share an L2 congruence class or do not. The miss probe
//! flushes the lines the stores write, so each store misses the L2. The
//! hit probe flushes other lines of the same count, which the L2 does not
//! hold, so each store hits.
//!
//! The L2 has six read-and-claim machines, so the fetches of a run of
//! store misses queue past the sixth line. The hit probe's flushes queue
//! on the same machines. A sync waits for the last task of each machine.
//! A store miss that finds all six machines busy takes longer to fetch
//! its line than one that finds a free machine.
//! The cycles a miss run adds to the same hit run are the rounds of the
//! fetches, less the rounds of the hit run's flushes.

use crate::console_ppu_issue_timing::{
    assert_known_differences, assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
    Side,
};
use cellgov_ps3_abi::hw::ppu_issue::{
    PPU_CYCLES_PER_TB_TICK, PPU_L2_RC_MACHINES, PPU_STORE_MISS_FETCH_CYCLES,
};

/// The probe whose captures this file replays, and the probe of the loops
/// with the flush on other lines.
const MISS: &str = "ppu_issue_store_miss_machines";
const HIT: &str = "ppu_issue_store_hit_machines";

/// The payload's words of each probe.
const MISS_WORDS: usize = 34;
const HIT_WORDS: usize = 26;

/// The payload's last word when the probe wrote every word.
const MISS_DONE: u64 = 0x5053_4D4D;
const HIT_DONE: u64 = 0x5053_4D48;

/// The first line every case stores to, in the replay's memory, and the
/// first line the hit loops flush.
const X: u64 = 0x8000;
const FLUSH: u64 = X + 0x8000;

/// The second line of a pair that shares X's L2 congruence class, and the
/// one that does not.
const SAME_CLASS: u64 = X + 0x1_0000;
const OTHER_CLASS: u64 = X + 0x1_0080;

/// The value the stores write.
const V: u64 = 0x5354_4F52;

/// The barrier after the stores.
const LWSYNC: u32 = 0x7C20_04AC;
const SYNC: u32 = 0x7C00_04AC;

/// The dependent `addi` after the barrier.
const CHAIN: usize = 256;

/// The lengths of the runs, each with an `lwsync` and a `sync`.
const RUNS: [usize; 5] = [1, 6, 7, 12, 13];

/// What a case stores to.
#[derive(Clone, Copy)]
enum Stores {
    /// This many consecutive lines from X, with the flush from the line.
    Run(usize, u64),
    /// X and the second line of a pair.
    Pair(u64),
}

/// The miss probe's cases in its order: the stores and the barrier.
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

/// The hit probe's cases in its order.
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

/// `mr r6,r5`, `dcbf 0,r6` and `addi r6,r6,128`, `sync`, `stw r8,d(r3)`,
/// the barrier, [`CHAIN`] times `addi r9,r9,1`, then `bdnz`, as the built
/// image holds a run's loop. A pair's loop flushes with `dcbf 0,r3` and
/// `dcbf 0,r4` and stores with `stw r8,0(r3)` and `stw r8,0(r4)`.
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

/// The replay of case `c` of `cases`.
fn case(cases: &[(Stores, u32)], c: usize) -> Replay {
    let (stores, barrier) = cases[c];
    let mut seeds = vec![Seed::Gpr(3, X), Seed::Gpr(8, V)];
    match stores {
        Stores::Run(_, flush) => seeds.push(Seed::Gpr(5, flush)),
        Stores::Pair(y) => seeds.push(Seed::Gpr(4, y)),
    }
    // A ring past the second line of a pair and the hit probe's flushed
    // lines gives the replay the memory.
    seeds.push(Seed::Ring(30, 0x2_0000, 0x1000, false));
    Replay {
        loop_index: c,
        words: Box::leak(body(stores, barrier).into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// Each case's smallest cycles an iteration on the console.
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

/// No sibling: each loop replays alone.
const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// Iterations each replay times, after as many that warm it.
const LOOPS: u64 = 8;

fn replays(cases: &[(Stores, u32)]) -> Vec<f64> {
    (0..cases.len())
        .map(|c| {
            replay_beside_for(&case(cases, c), 0, &ALONE, LOOPS)
                .unwrap_or_else(|| panic!("case {c} faults"))
        })
        .collect()
}

/// Every loop of the miss probe, then every loop of the hit probe, as
/// CellGov times them.
fn cellgov() -> Vec<f64> {
    [replays(&miss_cases()), replays(&hit_cases())].concat()
}

/// Every loop of the miss probe, then every loop of the hit probe, as the
/// console times them.
fn console() -> Vec<f64> {
    let miss_loops = miss_cases().len();
    let hit_loops = hit_cases().len();
    [
        console_of(MISS, MISS_WORDS, MISS_DONE, miss_loops),
        console_of(HIT, HIT_WORDS, HIT_DONE, hit_loops),
    ]
    .concat()
}

/// The index in [`cellgov`] and [`console`] of the miss probe's case `c`
/// and of the hit probe's.
const fn miss_loop(c: usize) -> usize {
    c
}
const fn hit_loop(c: usize) -> usize {
    MISS_LOOPS + c
}

/// The loops of the miss probe.
const MISS_LOOPS: usize = 14;

/// The cycles an iteration of the `sync` loop of run `r` of [`RUNS`] that
/// the stores' misses add to the same loop with the stores' hits.
fn miss_cost(cycles: &[f64], r: usize) -> f64 {
    cycles[miss_loop(2 * r + 1)] - cycles[hit_loop(2 * r + 1)]
}

/// The cycles the misses of run `to` add over the misses of run `from`,
/// both indices of [`RUNS`].
fn step(cycles: &[f64], from: usize, to: usize) -> f64 {
    miss_cost(cycles, to) - miss_cost(cycles, from)
}

/// The cycles a pair's `sync` loop takes with both lines in one L2
/// congruence class over the loop with the lines in two.
fn same_class_cost(cycles: &[f64]) -> f64 {
    cycles[miss_loop(10)] - cycles[miss_loop(11)]
}

/// The runs that start a round of the read-and-claim machines: the
/// seventh line and the thirteenth, and the runs one line fewer.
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

/// The largest share of the console's step that a model's step may differ
/// by.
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

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.20;

/// The loops the model holds within [`BAND`] of the console.
fn held() -> Vec<usize> {
    let miss = [0, 1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 12, 13].map(miss_loop);
    let hit = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(hit_loop);
    [miss.to_vec(), hit.to_vec()].concat()
}

/// The loops the model holds below the console by more than [`BAND`]: the
/// `lwsync` loop of twelve store misses.
fn under() -> Vec<usize> {
    [6].map(miss_loop).to_vec()
}

#[test]
fn each_held_loop_comes_within_the_band_of_the_console() {
    let (console, cellgov) = (console(), cellgov());
    assert_loops_within_band(held(), BAND, |k| cellgov[k], |k| console[k]);
}

#[test]
fn the_lwsync_loop_of_twelve_store_misses_takes_the_console_longer_than_cellgov() {
    let (console, cellgov) = (console(), cellgov());
    assert_known_differences(
        under().into_iter().map(|k| (k, Side::Under)),
        BAND,
        |k| cellgov[k],
        |k| console[k],
    );
}
