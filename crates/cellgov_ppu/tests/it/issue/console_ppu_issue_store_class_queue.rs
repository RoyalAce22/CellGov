//! Checks the `ppu_issue_store_class_queue` console capture for the cost
//! of stores to lines in the same L2 congruence class.
//!
//! The second store to the same class waits for the first fetch. The L2
//! store queue unloads in order, so later stores also wait.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_STORE_MISS_FETCH_CYCLES};

const PROBE: &str = "ppu_issue_store_class_queue";

const WORDS: usize = 22;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5053_4351;

const X: u64 = 0x8000;

/// The lines of the pairs: A and A' share an L2 congruence class, and B
/// and B' share another.
const PAIRS: [u64; 4] = [X, X + 0x1_0000, X + 0x80, X + 0x1_0080];

const FOUR: [u64; 4] = [X, X + 0x80, X + 0x100, X + 0x180];

const V: u64 = 0x5354_4F52;

const LWSYNC: u32 = 0x7C20_04AC;
const SYNC: u32 = 0x7C00_04AC;

const CHAIN: usize = 256;

const LINE_REGS: [u32; 4] = [8, 7, 6, 5];

/// Cases in console payload order.
const CASES: [([u64; 4], usize, u32); 8] = [
    (PAIRS, 2, LWSYNC),
    (PAIRS, 2, SYNC),
    (PAIRS, 3, LWSYNC),
    (PAIRS, 3, SYNC),
    (PAIRS, 4, LWSYNC),
    (PAIRS, 4, SYNC),
    (FOUR, 4, LWSYNC),
    (FOUR, 4, SYNC),
];

/// The `sync` loops of the pair alone, of the pair and a line in another
/// class, and of the two pairs.
const PAIR: usize = 1;
const PAIR_THEN_LINE: usize = 3;
const TWO_PAIRS: usize = 5;

/// Reconstructs the loop from the built probe image.
fn body(n: usize, barrier: u32) -> Vec<u32> {
    let regs = &LINE_REGS[..n];
    let mut words: Vec<u32> = regs.iter().map(|&r| 0x7C00_00AC | (r << 11)).collect();
    words.push(SYNC);
    words.extend(regs.iter().map(|&r| 0x9080_0000 | (r << 16)));
    words.push(barrier);
    words.extend(std::iter::repeat_n(0x3929_0001u32, CHAIN));
    let back = 4 * words.len() as i32;
    words.push(0x4200_0000 | (back.wrapping_neg() as u32 & 0xFFFC));
    words
}

fn case(c: usize) -> Replay {
    let (lines, n, barrier) = CASES[c];
    let mut seeds = vec![Seed::Gpr(4, V)];
    seeds.extend(
        LINE_REGS
            .iter()
            .zip(lines)
            .map(|(&r, line)| Seed::Gpr(r as usize, line)),
    );
    seeds.push(Seed::Ring(30, 0x2_0000, 0x1000, false));
    Replay {
        loop_index: c,
        words: Box::leak(body(n, barrier).into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// Fastest console run per case, in cycles per iteration.
fn console() -> Vec<f64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 4 * WORDS);
    let word = |i: usize| {
        u64::from(u32::from_be_bytes(
            p[4 * i..4 * i + 4].try_into().expect("4"),
        ))
    };
    assert_eq!(word(2), CHAIN as u64, "the probe's chain");
    assert_eq!(word(WORDS - 2), 1, "every stored word held");
    assert_eq!(word(WORDS - 1), DONE, "the probe wrote every word");
    let iterations = word(1);
    (0..CASES.len())
        .map(|c| (word(4 + 2 * c) * PPU_CYCLES_PER_TB_TICK) as f64 / iterations as f64)
        .collect()
}

const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// Iterations per replay phase. The warmup and timed phases are equal.
const LOOPS: u64 = 8;

fn cellgov() -> Vec<f64> {
    (0..CASES.len())
        .map(|c| {
            replay_beside_for(&case(c), 0, &ALONE, LOOPS)
                .unwrap_or_else(|| panic!("case {c} faults"))
        })
        .collect()
}

/// The cycles the `sync` loop `c` takes over the loop of the pair alone.
fn over_pair(cycles: &[f64], c: usize) -> f64 {
    cycles[c] - cycles[PAIR]
}

#[test]
fn a_second_pair_in_another_class_waits_behind_the_first_pair_for_more_than_a_fetch() {
    let fetch = PPU_STORE_MISS_FETCH_CYCLES as f64;
    for (who, cycles) in [("console", console()), ("CellGov", cellgov())] {
        let more = over_pair(&cycles, TWO_PAIRS);
        assert!(
            more > fetch,
            "{who}: a second pair adds {more:.0} cycles to a sync, a fetch takes {fetch:.0}"
        );
    }
}

/// Allowed relative difference from the console step.
const STEP_BAND: f64 = 0.15;

#[test]
fn the_stores_behind_a_pair_in_one_class_add_the_cycles_the_console_adds() {
    let (console, cellgov) = (console(), cellgov());
    for c in [PAIR_THEN_LINE, TWO_PAIRS] {
        let (run, model) = (over_pair(&console, c), over_pair(&cellgov, c));
        assert!(
            (model - run).abs() <= STEP_BAND * run,
            "loop {c}: the stores behind the pair add {model:.0} cycles to a sync in CellGov, \
             {run:.0} on the console",
        );
    }
}

/// Allowed relative difference from the console timing.
const BAND: f64 = 0.20;

#[test]
fn each_loop_comes_within_the_band_of_the_console() {
    let (console, cellgov) = (console(), cellgov());
    assert_eq!(console.len(), CASES.len(), "every loop of the probe");
    assert_eq!(cellgov.len(), console.len(), "one CellGov time a loop");
    assert_loops_within_band(0..console.len(), BAND, |k| cellgov[k], |k| console[k]);
}
