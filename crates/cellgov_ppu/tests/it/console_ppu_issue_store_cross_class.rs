//! CellGov's PPU timing against the `ppu_issue_store_cross_class` console
//! capture. Each loop flushes the lines L0, L1, L0a, L1a and O, runs a
//! `sync`, stores 8 bytes across L0 and L1, stores a word to a second
//! line S, runs a `sync` and 256 dependent `addi`. L0a is in L0's L2
//! congruence class, L1a is in L1's, and O is in a third. A case either
//! leaves L0 and L1 missing from the L2, or loads L0 first so the L2
//! holds it.
//!
//! The store across L0 and L1 takes a machine for each line the L2 does
//! not hold, so a store to a line of the same class as one of them waits
//! for that machine and the `sync` waits for a second fetch.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_STORE_MISS_FETCH_CYCLES};

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_store_cross_class";

/// The payload's words.
const WORDS: usize = 17;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5053_4343;

/// The first line the stores write, in the replay's memory.
const X: u64 = 0x8000;

/// The value the stores write.
const V: u64 = 0x5354_4F52;

/// The dependent `addi` after the last `sync`.
const CHAIN: usize = 256;

const SYNC: u32 = 0x7C00_04AC;

/// `dcbf 0,r5`, `dcbf 0,r6`, `dcbf 0,r7` and `dcbf 0,r8`.
const DCBF: [u32; 4] = [0x7C00_28AC, 0x7C00_30AC, 0x7C00_38AC, 0x7C00_40AC];

/// `addi r12,r5,128` and `dcbf 0,r12`: the flush of L1.
const FLUSH_L1: [u32; 2] = [0x3985_0080, 0x7C00_60AC];

/// `lwz r12,0(r5)`: the load that gives the L2 the line L0.
const LOAD_L0: u32 = 0x8185_0000;

/// `std r10,124(r5)`: 8 bytes across L0 and L1.
const CROSS: u32 = 0xF945_007C;

/// Whether the L2 holds L0, and the register of the second store's line.
#[derive(Clone, Copy, Debug)]
struct Case {
    holds_l0: bool,
    /// 8 for O, 6 for L0a, 7 for L1a.
    second: u32,
}

/// The cases in the probe's order.
const CASES: [Case; 6] = [
    Case {
        holds_l0: false,
        second: 8,
    },
    Case {
        holds_l0: false,
        second: 6,
    },
    Case {
        holds_l0: false,
        second: 7,
    },
    Case {
        holds_l0: true,
        second: 8,
    },
    Case {
        holds_l0: true,
        second: 6,
    },
    Case {
        holds_l0: true,
        second: 7,
    },
];

/// Indexes in [`CASES`].
const MISS_O: usize = 0;
const MISS_L0A: usize = 1;
const MISS_L1A: usize = 2;
const HELD_O: usize = 3;
const HELD_L0A: usize = 4;
const HELD_L1A: usize = 5;

/// The loop of `case` as the probe builds it, from its aligned label
/// through the `bdnz`.
fn words(case: Case) -> Vec<u32> {
    let mut words = vec![DCBF[0], FLUSH_L1[0], FLUSH_L1[1]];
    words.extend(&DCBF[1..]);
    words.push(SYNC);
    if case.holds_l0 {
        words.extend([LOAD_L0, SYNC]);
    }
    // `stw r10,0(S)`.
    words.extend([CROSS, 0x9140_0000 | case.second << 16, SYNC]);
    words.extend(std::iter::repeat_n(0x3929_0001u32, CHAIN));
    let back = 4 * words.len() as i32;
    words.push(0x4200_0000 | (back.wrapping_neg() as u32 & 0xFFFC));
    words
}

/// The replay of case `c`.
fn replay(c: usize) -> Replay {
    let seeds = vec![
        Seed::Gpr(5, X),
        Seed::Gpr(6, X + 0x1_0000),
        Seed::Gpr(7, X + 0x1_0080),
        Seed::Gpr(8, X + 256),
        Seed::Gpr(10, V),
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

/// The cycles an iteration that case `to` takes over case `from`.
fn step(cycles: &[f64], from: usize, to: usize) -> f64 {
    cycles[to] - cycles[from]
}

#[test]
fn a_store_across_two_missing_lines_takes_a_machine_in_each_lines_class() {
    let fetch = PPU_STORE_MISS_FETCH_CYCLES as f64;
    for (who, cycles) in [("console", console()), ("CellGov", cellgov())] {
        for (case, name) in [
            (MISS_L0A, "the first line's"),
            (MISS_L1A, "the second line's"),
        ] {
            let wait = step(&cycles, MISS_O, case);
            assert!(
                wait > fetch / 2.0,
                "{who}: a store to {name} class adds {wait:.0} cycles to a sync"
            );
        }
    }
}

#[test]
fn a_first_line_the_l2_holds_takes_no_machine_and_the_second_line_takes_its_own() {
    let fetch = PPU_STORE_MISS_FETCH_CYCLES as f64;
    for (who, cycles) in [("console", console()), ("CellGov", cellgov())] {
        let second = step(&cycles, HELD_O, HELD_L1A);
        assert!(
            second > fetch / 2.0,
            "{who}: a store to the second line's class adds {second:.0} cycles to a sync"
        );
        let first = step(&cycles, HELD_O, HELD_L0A);
        assert!(
            first < fetch / 2.0,
            "{who}: a store to the held first line's class adds {first:.0} cycles to a sync"
        );
    }
}

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.20;

#[test]
fn each_loop_replays_within_the_band_of_the_console() {
    let (console, cellgov) = (console(), cellgov());
    assert_loops_within_band(0..CASES.len(), BAND, |c| cellgov[c], |c| console[c]);
}
