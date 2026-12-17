//! CellGov's PPU timing against the `ppu_issue_load_miss_machines`
//! console capture. Each loop flushes 8 lines it stores to and 8 lines it
//! loads or touches, runs a `sync`, then runs its body, a `sync` and 256
//! dependent `addi`. A body is one of:
//! - n touches or n loads of lines the L2 does not hold, then a store to
//!   a line the L2 does not hold, or no store;
//! - m stores to lines the L2 does not hold, then a load of a line the L2
//!   does not hold whose word the chain adds.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_LOAD_MISS_RC_CYCLES};

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_load_miss_machines";

/// The payload's words.
const WORDS: usize = 52;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x504C_4D4D;

/// The first line the stores write, in the replay's memory, and the first
/// line the touches and the loads read.
const X: u64 = 0x8000;
const FAR: u64 = X + 0x8000;

/// The value the stores write.
const V: u64 = 0x5354_4F52;

const SYNC: u32 = 0x7C00_04AC;

/// The dependent `addi` after the last `sync`.
const CHAIN: usize = 256;

/// The accesses before the last `sync` of one case.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Body {
    /// n touches, then a store or none.
    Touches(usize, bool),
    /// n loads whose words no instruction uses, then a store or none.
    Loads(usize, bool),
    /// m stores, then a load whose word the chain adds.
    Stores(usize),
}

/// The cases in the probe's order.
const CASES: [Body; 23] = [
    Body::Touches(0, true),
    Body::Touches(1, true),
    Body::Touches(2, true),
    Body::Touches(4, true),
    Body::Touches(5, true),
    Body::Touches(6, true),
    Body::Touches(7, true),
    Body::Touches(8, true),
    Body::Loads(1, true),
    Body::Loads(2, true),
    Body::Loads(4, true),
    Body::Loads(5, true),
    Body::Loads(6, true),
    Body::Loads(7, true),
    Body::Loads(8, true),
    Body::Touches(6, false),
    Body::Touches(8, false),
    Body::Loads(6, false),
    Body::Loads(8, false),
    Body::Stores(0),
    Body::Stores(5),
    Body::Stores(6),
    Body::Stores(7),
];

/// The index in [`CASES`] of `body`.
fn index(body: Body) -> usize {
    CASES
        .iter()
        .position(|c| *c == body)
        .expect("the probe has the case")
}

/// `stw r8,d(r3)` for the first `m` lines.
fn stores(m: usize) -> impl Iterator<Item = u32> {
    (0..m as u32).map(|i| 0x9103_0000 | (i * 128))
}

/// The loop of `body` as the built image holds it: `mr r6,r3`, `dcbf 0,r6`
/// and `addi r6,r6,128` for 8 lines, `mr r6,r5`, the same flush, `sync`,
/// the body, `sync`, [`CHAIN`] times `addi r9,r9,1`, then `bdnz`.
fn words(body: Body) -> Vec<u32> {
    let mut words = Vec::new();
    for from in [0x7C66_1B78, 0x7CA6_2B78] {
        words.push(from);
        for _ in 0..8 {
            words.extend([0x7C00_30AC, 0x38C6_0080]);
        }
    }
    words.push(SYNC);
    match body {
        Body::Touches(n, store) => {
            // `mr r6,r5`, then `dcbt 0,r6` and `addi r6,r6,128` for each line.
            words.push(0x7CA6_2B78);
            for _ in 0..n {
                words.extend([0x7C00_322C, 0x38C6_0080]);
            }
            words.extend(stores(usize::from(store)));
        }
        Body::Loads(n, store) => {
            // `lwz r(14 + i),128 i(r5)` for each line.
            words.extend((0..n as u32).map(|i| 0x81C5_0000 + (i << 21) + i * 128));
            words.extend(stores(usize::from(store)));
        }
        Body::Stores(m) => {
            words.extend(stores(m));
            // `lwz r14,0(r5)`, `add r9,r9,r14`.
            words.extend([0x81C5_0000, 0x7D29_7214]);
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
        Seed::Gpr(3, X),
        Seed::Gpr(5, FAR),
        Seed::Gpr(8, V),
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

/// The least step, in cycles an iteration, that shows an access waiting
/// for a read-and-claim machine: half of what one task keeps a machine.
const MACHINE_WAIT: f64 = PPU_LOAD_MISS_RC_CYCLES as f64 / 2.0;

/// The cycles an iteration that `more` takes beyond `fewer`.
fn step(cycles: &[f64], more: Body, fewer: Body) -> f64 {
    cycles[index(more)] - cycles[index(fewer)]
}

/// Six load misses take the six machines, so a seventh and an eighth wait
/// for the first ones' fetches.
#[test]
fn a_seventh_load_miss_waits_for_a_machine() {
    let (console, cellgov) = (console(), cellgov());
    let seen = step(&console, Body::Loads(8, false), Body::Loads(6, false));
    for (who, cycles) in [("console", &console), ("CellGov", &cellgov)] {
        let more = step(cycles, Body::Loads(8, false), Body::Loads(6, false));
        assert!(
            more > MACHINE_WAIT && more > seen / 2.0,
            "{who}: 8 load misses take {more:.0} cycles more than 6, the console {seen:.0}",
        );
    }
}

#[test]
fn a_store_miss_and_a_load_or_touch_miss_wait_for_each_other_s_fetch_that_started_before_it() {
    let (console, cellgov) = (console(), cellgov());
    // Each row: a body, the body without the later miss, and whether that
    // miss waits for an earlier fetch. A store miss after 8 load misses
    // waits for none: it fetches beside the seventh and the eighth, which
    // wait for machines. A load miss after 6 store misses also waits for a
    // machine, so it takes a step more than after 5.
    let rows = [
        (Body::Loads(1, true), Body::Touches(0, true), true),
        (Body::Loads(6, true), Body::Loads(6, false), true),
        (Body::Loads(8, true), Body::Loads(8, false), false),
        (Body::Stores(5), Body::Stores(0), true),
        (Body::Stores(6), Body::Stores(0), true),
        (Body::Stores(6), Body::Stores(5), true),
        (Body::Touches(1, true), Body::Touches(0, true), true),
    ];
    for (more, fewer, waits) in rows {
        let seen = step(&console, more, fewer);
        for (who, cycles) in [("console", &console), ("CellGov", &cellgov)] {
            let took = step(cycles, more, fewer);
            let waited = took > MACHINE_WAIT && took > seen / 2.0;
            assert_eq!(
                waited, waits,
                "{who}: {more:?} takes {took:.0} cycles more than {fewer:?}, the console {seen:.0}",
            );
        }
    }
}

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.20;

#[test]
fn each_loop_comes_within_the_band_of_the_console() {
    let (console, cellgov) = (console(), cellgov());
    assert_loops_within_band(0..CASES.len(), BAND, |c| cellgov[c], |c| console[c]);
}
