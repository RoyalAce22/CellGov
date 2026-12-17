//! CellGov's PPU timing against the `ppu_issue_store_class_queue` console
//! capture. Each loop flushes the lines it stores to, stores a word to
//! each line, runs one barrier and 256 dependent `addi`. The barrier is
//! an `lwsync` or a `sync`. The stores are:
//! - a pair of lines in one L2 congruence class;
//! - the pair, then a line in another class;
//! - the pair, then a second pair in another class;
//! - four lines in four classes.
//!
//! The second store of a pair waits for the first one's read-and-claim
//! machine to fetch the line. The L2 store queue unloads first in, first
//! out, so the stores behind that store wait too.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_STORE_MISS_FETCH_CYCLES};

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_store_class_queue";

/// The payload's words.
const WORDS: usize = 22;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5053_4351;

/// The first line every case stores to, in the replay's memory.
const X: u64 = 0x8000;

/// The lines of the pairs: A and A' share an L2 congruence class, and B
/// and B' share another.
const PAIRS: [u64; 4] = [X, X + 0x1_0000, X + 0x80, X + 0x1_0080];

/// Four lines in four L2 congruence classes.
const FOUR: [u64; 4] = [X, X + 0x80, X + 0x100, X + 0x180];

/// The value the stores write.
const V: u64 = 0x5354_4F52;

/// The barrier after the stores.
const LWSYNC: u32 = 0x7C20_04AC;
const SYNC: u32 = 0x7C00_04AC;

/// The dependent `addi` after the barrier.
const CHAIN: usize = 256;

/// The registers that hold the lines, in store order.
const LINE_REGS: [u32; 4] = [8, 7, 6, 5];

/// The probe's cases in its order: the lines, how many of them the loop
/// stores to, and the barrier.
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

/// `dcbf 0,rN` for each line, `sync`, `stw r4,0(rN)` for each line, the
/// barrier, [`CHAIN`] times `addi r9,r9,1`, then `bdnz`, as the built
/// image holds each loop.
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

/// The replay of case `c`.
fn case(c: usize) -> Replay {
    let (lines, n, barrier) = CASES[c];
    let mut seeds = vec![Seed::Gpr(4, V)];
    seeds.extend(
        LINE_REGS
            .iter()
            .zip(lines)
            .map(|(&r, line)| Seed::Gpr(r as usize, line)),
    );
    // A ring past the last line gives the replay the memory.
    seeds.push(Seed::Ring(30, 0x2_0000, 0x1000, false));
    Replay {
        loop_index: c,
        words: Box::leak(body(n, barrier).into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// Each case's smallest cycles an iteration on the console.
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

/// No sibling: each loop replays alone.
const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// The iterations that each replay times, after as many iterations that warm it.
const LOOPS: u64 = 8;

/// Each case's cycles an iteration in CellGov.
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

/// The largest share of the console's step that a model's step may differ
/// by.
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

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.20;

#[test]
fn each_loop_comes_within_the_band_of_the_console() {
    let (console, cellgov) = (console(), cellgov());
    assert_eq!(console.len(), CASES.len(), "every loop of the probe");
    assert_eq!(cellgov.len(), console.len(), "one CellGov time a loop");
    assert_loops_within_band(0..console.len(), BAND, |k| cellgov[k], |k| console[k]);
}
