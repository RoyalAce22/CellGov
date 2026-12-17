//! CellGov's PPU timing against the `ppu_issue_store_cross_class` and
//! `ppu_issue_load_cross_class` console captures. Each loop flushes the
//! lines L0, L1, L0a, L1a and O, runs a `sync`, then accesses 8 bytes
//! across L0 and L1 and a word of a second line S, runs a `sync` and 256
//! dependent `addi`. L0a is in L0's L2 congruence class, L1a is in L1's,
//! and O is in a third. A case either leaves L0 and L1 missing from the
//! L2, or loads L0 first so the L2 holds it.
//!
//! The store probe stores across L0 and L1, then stores to S. The load
//! probe loads S, then loads across L0 and L1. An access across L0 and L1
//! takes a machine for each line the L2 does not hold, in that line's
//! class. So an access of S in the class of one of those lines waits for
//! that line's machine, or makes that line wait for S's, and the `sync`
//! waits for a second fetch.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_STORE_MISS_FETCH_CYCLES};

/// The payload's words.
const WORDS: usize = 17;

/// The first line of the accesses, in the replay's memory.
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

/// One probe: its name, its end mark, and the words of its accesses of
/// L0 and L1 and of the line at register `s`.
struct Probe {
    name: &'static str,
    done: u64,
    accesses: fn(s: u32) -> [u32; 2],
}

/// The probes in name order.
const PROBES: [Probe; 2] = [
    Probe {
        name: "ppu_issue_load_cross_class",
        done: 0x504C_4343,
        // `lwz r10,0(S)`, then `ld r12,124(r5)`.
        accesses: |s| [0x8140_0000 | s << 16, 0xE985_007C],
    },
    Probe {
        name: "ppu_issue_store_cross_class",
        done: 0x5053_4343,
        // `std r10,124(r5)`, then `stw r10,0(S)`.
        accesses: |s| [0xF945_007C, 0x9140_0000 | s << 16],
    },
];

/// Whether the L2 holds L0, and the register of the line S.
#[derive(Clone, Copy, Debug)]
struct Case {
    holds_l0: bool,
    /// 8 for O, 6 for L0a, 7 for L1a.
    second: u32,
}

/// The cases in each probe's order.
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

/// The loop of `case` as `probe` builds it, from its aligned label
/// through the `bdnz`.
fn words(probe: &Probe, case: Case) -> Vec<u32> {
    let mut words = vec![DCBF[0], FLUSH_L1[0], FLUSH_L1[1]];
    words.extend(&DCBF[1..]);
    words.push(SYNC);
    if case.holds_l0 {
        words.extend([LOAD_L0, SYNC]);
    }
    words.extend((probe.accesses)(case.second));
    words.push(SYNC);
    words.extend(std::iter::repeat_n(0x3929_0001u32, CHAIN));
    let back = 4 * words.len() as i32;
    words.push(0x4200_0000 | (back.wrapping_neg() as u32 & 0xFFFC));
    words
}

/// The replay of case `c` of `probe`.
fn replay(probe: &Probe, c: usize) -> Replay {
    let seeds = vec![
        Seed::Gpr(5, X),
        Seed::Gpr(6, X + 0x1_0000),
        Seed::Gpr(7, X + 0x1_0080),
        Seed::Gpr(8, X + 256),
        Seed::Gpr(10, V),
        // A ring past the accessed lines gives the replay the memory.
        Seed::Ring(30, 0x2_0000, 0x1000, false),
    ];
    Replay {
        loop_index: c,
        words: Box::leak(words(probe, CASES[c]).into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// Each case's smallest cycles an iteration on the console.
fn console(probe: &Probe) -> Vec<f64> {
    let path = cellgov_micro_suite::required_capture!(probe.name, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 4 * WORDS);
    let word = |i: usize| {
        u64::from(u32::from_be_bytes(
            p[4 * i..4 * i + 4].try_into().expect("4"),
        ))
    };
    assert_eq!(word(2), CHAIN as u64, "{}: the probe's chain", probe.name);
    assert_eq!(
        word(WORDS - 1),
        probe.done,
        "{}: the probe wrote every word",
        probe.name
    );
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
fn cellgov(probe: &Probe) -> Vec<f64> {
    (0..CASES.len())
        .map(|c| {
            replay_beside_for(&replay(probe, c), 0, &ALONE, LOOPS)
                .unwrap_or_else(|| panic!("{}: case {c} faults", probe.name))
        })
        .collect()
}

/// The cycles an iteration that case `to` takes over case `from`.
fn step(cycles: &[f64], from: usize, to: usize) -> f64 {
    cycles[to] - cycles[from]
}

/// Each probe's console cycles and CellGov cycles, labelled.
fn both() -> Vec<(String, Vec<f64>)> {
    PROBES
        .iter()
        .flat_map(|probe| {
            [
                (format!("{} console", probe.name), console(probe)),
                (format!("{} CellGov", probe.name), cellgov(probe)),
            ]
        })
        .collect()
}

#[test]
fn an_access_across_two_missing_lines_takes_a_machine_in_each_lines_class() {
    let fetch = PPU_STORE_MISS_FETCH_CYCLES as f64;
    let runs = both();
    assert_eq!(runs.len(), 2 * PROBES.len());
    for (who, cycles) in runs {
        for (case, name) in [
            (MISS_L0A, "the first line's"),
            (MISS_L1A, "the second line's"),
        ] {
            let wait = step(&cycles, MISS_O, case);
            assert!(
                wait > fetch / 2.0,
                "{who}: an access of {name} class adds {wait:.0} cycles to a sync"
            );
        }
    }
}

#[test]
fn a_first_line_the_l2_holds_takes_no_machine_and_the_second_line_takes_its_own() {
    let fetch = PPU_STORE_MISS_FETCH_CYCLES as f64;
    let runs = both();
    assert_eq!(runs.len(), 2 * PROBES.len());
    for (who, cycles) in runs {
        let second = step(&cycles, HELD_O, HELD_L1A);
        assert!(
            second > fetch / 2.0,
            "{who}: an access of the second line's class adds {second:.0} cycles to a sync"
        );
        let first = step(&cycles, HELD_O, HELD_L0A);
        assert!(
            first < fetch / 2.0,
            "{who}: an access of the held first line's class adds {first:.0} cycles to a sync"
        );
    }
}

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.20;

#[test]
fn each_loop_replays_within_the_band_of_the_console() {
    for probe in &PROBES {
        let (console, cellgov) = (console(probe), cellgov(probe));
        assert_loops_within_band(0..CASES.len(), BAND, |c| cellgov[c], |c| console[c]);
    }
}
