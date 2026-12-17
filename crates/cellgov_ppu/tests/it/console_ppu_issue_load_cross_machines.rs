//! CellGov's PPU timing against the `ppu_issue_load_cross_machines`
//! console capture. Each loop flushes 16 lines, runs a `sync`, then runs
//! its body, a `sync` and 256 dependent `addi`. A body is one of:
//! - n loads that each cross from one line the L2 does not hold into the
//!   next;
//! - n loads of one such line each;
//! - nothing.

use crate::console_ppu_issue_timing::{
    assert_known_differences, assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
    Side,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_load_cross_machines";

/// The payload's words.
const WORDS: usize = 21;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x504C_434D;

/// The first line the loads read, in the replay's memory.
const FAR: u64 = 0x1_0000;

/// The dependent `addi` after the last `sync`.
const CHAIN: usize = 256;

const SYNC: u32 = 0x7C00_04AC;

/// The accesses before the last `sync` of one case.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Body {
    None,
    /// n loads that each cross two lines.
    Cross(usize),
    /// n loads of one line each.
    Single(usize),
}

/// The cases in the probe's order.
const CASES: [Body; 8] = [
    Body::None,
    Body::Cross(3),
    Body::Cross(4),
    Body::Cross(6),
    Body::Cross(7),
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
    match body {
        Body::None => {}
        // `ld r(14 + i),256 i + 124(r5)` for each load.
        Body::Cross(n) => {
            words.extend((0..n as u32).map(|i| 0xE9C5_0000 + (i << 21) + (i * 256 + 124)));
        }
        // `lwz r(14 + i),128 i(r5)` for each load.
        Body::Single(n) => {
            words.extend((0..n as u32).map(|i| 0x81C5_0000 + (i << 21) + i * 128));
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
        // A ring past the read lines gives the replay the memory.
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

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.20;

/// The cases of loads that each cross two lines. On the console each such
/// load takes about one trip from memory more than the loop with no load,
/// 477 to 540 cycles each, so no two overlap, and a run of them never
/// holds more than one read-and-claim machine at a time. The model
/// overlaps their trips, so each costs it a fraction of a trip.
const CROSS: [Body; 4] = [
    Body::Cross(3),
    Body::Cross(4),
    Body::Cross(6),
    Body::Cross(7),
];

/// The index in [`CASES`] of `body`.
fn index(body: Body) -> usize {
    CASES
        .iter()
        .position(|c| *c == body)
        .expect("the probe has the case")
}

#[test]
fn each_loop_without_a_crossing_load_comes_within_the_band_of_the_console() {
    let (console, cellgov) = (console(), cellgov());
    let held = (0..CASES.len()).filter(|&c| !CROSS.contains(&CASES[c]));
    assert_loops_within_band(held, BAND, |c| cellgov[c], |c| console[c]);
}

#[test]
fn loads_that_cross_into_a_second_line_take_the_console_longer_than_cellgov() {
    let (console, cellgov) = (console(), cellgov());
    assert_known_differences(
        CROSS.map(|body| (index(body), Side::Under)),
        BAND,
        |c| cellgov[c],
        |c| console[c],
    );
}
