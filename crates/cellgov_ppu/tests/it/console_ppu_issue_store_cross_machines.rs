//! CellGov's PPU timing against the `ppu_issue_store_cross_machines`
//! console capture. Each loop flushes 16 lines, runs a `sync`, then runs
//! its body, a `sync` and 256 dependent `addi`. A body is one of:
//! - n stores that each cross from one line the L2 does not hold into the
//!   next;
//! - n stores to one such line each;
//! - nothing.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_STORE_MISS_FETCH_CYCLES};

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_store_cross_machines";

/// The payload's words.
const WORDS: usize = 25;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5053_434D;

/// The first line the stores write, in the replay's memory.
const FAR: u64 = 0x1_0000;

/// The dependent `addi` after the last `sync`.
const CHAIN: usize = 256;

const SYNC: u32 = 0x7C00_04AC;

/// The accesses before the last `sync` of one case.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Body {
    None,
    /// n stores that each cross two lines.
    Cross(usize),
    /// n stores to one line each.
    Single(usize),
}

/// The cases in the probe's order.
const CASES: [Body; 10] = [
    Body::None,
    Body::Cross(3),
    Body::Cross(4),
    Body::Cross(6),
    Body::Cross(7),
    Body::Single(3),
    Body::Single(4),
    Body::Single(6),
    Body::Single(7),
    Body::Single(8),
];

/// The loop of `body` as the probe builds it: `mr r6,r5`, `dcbf 0,r6` and
/// `addi r6,r6,128` for 16 lines, `sync`, the body, `sync`, [`CHAIN`]
/// times `addi r9,r9,1`, then `bdnz`.
fn words(body: Body) -> Vec<u32> {
    let mut words = vec![0x7CA6_2B78];
    for _ in 0..16 {
        words.extend([0x7C00_30AC, 0x38C6_0080]);
    }
    words.push(SYNC);
    // The probe's compiler gives the stored zero the chain's register, as
    // both start at 0, so each store reads the chain's count.
    match body {
        Body::None => {}
        // `std r9,256 i + 124(r5)` for each store.
        Body::Cross(n) => {
            words.extend((0..n as u32).map(|i| 0xF925_0000 + (i * 256 + 124)));
        }
        // `std r9,128 i(r5)` for each store.
        Body::Single(n) => {
            words.extend((0..n as u32).map(|i| 0xF925_0000 + i * 128));
        }
    }
    words.push(SYNC);
    words.extend(std::iter::repeat_n(0x3929_0001u32, CHAIN));
    let back = 4 * words.len() as i32;
    words.push(0x4200_0000 | (back.wrapping_neg() as u32 & 0xFFFC));
    words
}

/// The replay of case `c`.
fn replay(c: usize) -> Replay {
    let seeds = vec![
        Seed::Gpr(5, FAR),
        // A ring past the written lines gives the replay the memory.
        Seed::Ring(30, 0x2_0000, 0x1000, false),
    ];
    Replay {
        loop_index: c,
        words: Box::leak(words(CASES[c]).into_boxed_slice()),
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

/// Iterations each replay times, after as many that warm it.
const LOOPS: u64 = 8;

/// Each case's cycles an iteration in CellGov.
fn cellgov() -> Vec<f64> {
    (0..CASES.len())
        .map(|c| {
            replay_beside_for(&replay(c), 0, &ALONE, LOOPS)
                .unwrap_or_else(|| panic!("case {c} faults"))
        })
        .collect()
}

/// The index in [`CASES`] of `body`.
fn index(body: Body) -> usize {
    CASES
        .iter()
        .position(|c| *c == body)
        .expect("the probe has the case")
}

/// The cycles an iteration that `to` takes over `from`.
fn step(cycles: &[f64], from: Body, to: Body) -> f64 {
    cycles[index(to)] - cycles[index(from)]
}

#[test]
fn a_store_across_two_missing_lines_takes_two_read_and_claim_machines() {
    let fetch = PPU_STORE_MISS_FETCH_CYCLES as f64;
    for (who, cycles) in [("console", console()), ("CellGov", cellgov())] {
        // The fourth such store brings the seventh and the eighth line.
        let round = step(&cycles, Body::Cross(3), Body::Cross(4));
        assert!(
            round > fetch / 2.0,
            "{who}: the fourth store across two lines adds {round:.0} cycles to a sync"
        );
        for n in [3, 4] {
            let like = step(&cycles, Body::Single(2 * n), Body::Cross(n)).abs();
            assert!(
                like < fetch / 2.0,
                "{who}: {n} stores across two lines differ by {like:.0} cycles from {} stores",
                2 * n,
            );
        }
    }
}

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.20;

#[test]
fn each_loop_replays_within_the_band_of_the_console() {
    let (console, cellgov) = (console(), cellgov());
    assert_loops_within_band(0..CASES.len(), BAND, |c| cellgov[c], |c| console[c]);
}
