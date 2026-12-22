//! Checks the `ppu_issue_store_cross_machines` console capture for the
//! cost of stores that cross L2 cache lines.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_STORE_MISS_FETCH_CYCLES};

const PROBE: &str = "ppu_issue_store_cross_machines";

const WORDS: usize = 25;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5053_434D;

const FAR: u64 = 0x1_0000;

const CHAIN: usize = 256;

const SYNC: u32 = 0x7C00_04AC;

/// The accesses before the last `sync` of one case.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Body {
    None,
    Cross(usize),
    Single(usize),
}

/// Cases in console payload order.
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

/// Reconstructs the loop from the built probe image.
fn words(body: Body) -> Vec<u32> {
    let mut words = vec![0x7CA6_2B78];
    for _ in 0..16 {
        words.extend([0x7C00_30AC, 0x38C6_0080]);
    }
    words.push(SYNC);
    // The compiler assigns the stored zero to the chain's register. Each
    // store therefore reads the current chain count.
    match body {
        Body::None => {}
        Body::Cross(n) => {
            words.extend((0..n as u32).map(|i| 0xF925_0000 + (i * 256 + 124)));
        }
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

fn replay(c: usize) -> Replay {
    let seeds = vec![
        Seed::Gpr(5, FAR),
        // A ring beyond the store targets reserves enough replay memory for them.
        Seed::Ring(30, 0x2_0000, 0x1000, false),
    ];
    Replay {
        loop_index: c,
        words: Box::leak(words(CASES[c]).into_boxed_slice()),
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
            replay_beside_for(&replay(c), 0, &ALONE, LOOPS)
                .unwrap_or_else(|| panic!("case {c} faults"))
        })
        .collect()
}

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

/// Allowed relative difference from the console timing.
const BAND: f64 = 0.20;

#[test]
fn each_loop_replays_within_the_band_of_the_console() {
    let (console, cellgov) = (console(), cellgov());
    assert_loops_within_band(0..CASES.len(), BAND, |c| cellgov[c], |c| console[c]);
}
