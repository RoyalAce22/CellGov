//! CellGov's PPU timing against the `ppu_issue_flush_miss_machines`
//! console capture. Each loop flushes the lines it stores to, runs a
//! `sync`, flushes a run of one, six or seven lines the L2 does not hold,
//! stores a word to each of the first lines, and runs a `sync` and 256
//! dependent `addi`. The lines it flushes second are other lines than the
//! stored ones, or the stored lines again. A loop has a `sync` between the
//! second flush and the stores, or has none.
//!
//! A `dcbf` of a line the L2 does not hold takes one of the six
//! read-and-claim machines of the L2, as the fetch of a line a store
//! finds missing does. With no `sync` between, a store miss waits for a
//! free machine and for the machine of a `dcbf` of a line in its own
//! congruence class. When the flushes hold every machine, the store miss
//! also takes longer to fetch its line. A `sync` between the two holds the
//! stores until every flush is done, so the loop with the `sync` shows the
//! cycles the overlap saves.

use crate::console_ppu_issue_timing::{
    assert_known_differences, assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
    Side,
};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_DCBF_MISS_SYNC_CYCLES};

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_flush_miss_machines";

/// The payload's words.
const WORDS: usize = 26;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5046_4D4D;

/// The first line every case stores to, in the replay's memory, and the
/// first of the lines the cases flush that no case writes.
const X: u64 = 0x8000;
const FLUSH: u64 = X + 0x8000;

/// The value the stores write.
const V: u64 = 0x5354_4F52;

const SYNC: u32 = 0x7C00_04AC;

/// The dependent `addi` after the last `sync`.
const CHAIN: usize = 256;

/// One case of the probe, in its order.
#[derive(Clone, Copy)]
struct Case {
    /// The lines each flush and the stores cover.
    lines: usize,
    /// Whether the second flush covers the stored lines again.
    same_class: bool,
    /// Whether a `sync` follows the second flush.
    sync_before_stores: bool,
}

const fn case_of(lines: usize, same_class: bool, sync_before_stores: bool) -> Case {
    Case {
        lines,
        same_class,
        sync_before_stores,
    }
}

/// The cases in the probe's order.
const CASES: [Case; 10] = [
    case_of(1, false, false),
    case_of(6, false, false),
    case_of(7, false, false),
    case_of(1, true, false),
    case_of(6, true, false),
    case_of(1, false, true),
    case_of(6, false, true),
    case_of(7, false, true),
    case_of(1, true, true),
    case_of(6, true, true),
];

/// The index in [`CASES`] of the case with these fields.
fn index(lines: usize, same_class: bool, sync_before_stores: bool) -> usize {
    CASES
        .iter()
        .position(|c| {
            c.lines == lines
                && c.same_class == same_class
                && c.sync_before_stores == sync_before_stores
        })
        .expect("the probe has the case")
}

/// `mr r6,r3`, `dcbf 0,r6` and `addi r6,r6,128` for each line, `sync`,
/// `mr r6,r5`, the same flush, a `sync` or not, `stw r8,d(r3)` for each
/// line, `sync`, [`CHAIN`] times `addi r9,r9,1`, then `bdnz`, as the
/// built image holds a loop.
fn body(case: Case) -> Vec<u32> {
    let flush = |from: u32| {
        let mut words = vec![from];
        for _ in 0..case.lines {
            words.extend([0x7C00_30AC, 0x38C6_0080]);
        }
        words
    };
    let mut words = flush(0x7C66_1B78);
    words.push(SYNC);
    words.extend(flush(0x7CA6_2B78));
    if case.sync_before_stores {
        words.push(SYNC);
    }
    words.extend((0..case.lines as u32).map(|i| 0x9103_0000 | (i * 128)));
    words.push(SYNC);
    words.extend(std::iter::repeat_n(0x3929_0001u32, CHAIN));
    let back = 4 * words.len() as i32;
    words.push(0x4200_0000 | (back.wrapping_neg() as u32 & 0xFFFC));
    words
}

/// The replay of case `c`.
fn replay(c: usize) -> Replay {
    let case = CASES[c];
    let flushed = if case.same_class { X } else { FLUSH };
    let seeds = vec![
        Seed::Gpr(3, X),
        Seed::Gpr(5, flushed),
        Seed::Gpr(8, V),
        // A ring past the flushed lines gives the replay the memory.
        Seed::Ring(30, 0x2_0000, 0x1000, false),
    ];
    Replay {
        loop_index: c,
        words: Box::leak(body(case).into_boxed_slice()),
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

/// The cycles an iteration that a `sync` between the second flush and the
/// stores adds to the loop of `lines` lines with the second flush on other
/// lines or on the stored ones.
fn sync_cost(cycles: &[f64], lines: usize, same_class: bool) -> f64 {
    cycles[index(lines, same_class, true)] - cycles[index(lines, same_class, false)]
}

/// The loops that pair an unsynced case with its synced control: the lines
/// each flush covers and whether the second flush covers the stored ones.
const PAIRS: [(usize, bool); 5] = [(1, false), (6, false), (7, false), (1, true), (6, true)];

/// The largest share of the console's `sync` cost that the model's may
/// differ by.
const SYNC_COST_BAND: f64 = 0.25;

/// The indices in [`PAIRS`] of the pairs of one line, whose `sync` cost the
/// model holds within [`SYNC_COST_BAND`].
const HELD_PAIRS: [usize; 2] = [0, 3];

/// The indices in [`PAIRS`] of the pairs of six or seven lines. The model's
/// `sync` cost for them is under the console's by more than
/// [`SYNC_COST_BAND`]: the model times the loops with no `sync` near the
/// console, and the loops with the `sync` about 6 percent under it.
const UNDER_PAIRS: [usize; 3] = [1, 2, 4];

/// The stores of a loop start when a machine is free. A `sync` before them
/// holds them until every flush is done, so it costs the loop the cycles
/// the stores' fetches overlap with the flushes. With one line, the stores
/// take a free machine and overlap the flush fully.
#[test]
fn a_sync_before_one_store_costs_the_loop_the_cycles_the_console_does() {
    let (console, cellgov) = (console(), cellgov());
    let misses: Vec<String> = HELD_PAIRS
        .map(|p| PAIRS[p])
        .iter()
        .filter_map(|&(lines, same_class)| {
            let (run, model) = (
                sync_cost(&console, lines, same_class),
                sync_cost(&cellgov, lines, same_class),
            );
            let within = (model - run).abs() <= SYNC_COST_BAND * run;
            (!within).then(|| {
                format!(
                    "{lines} lines, same class {same_class}: a sync before the stores costs \
                     {model:.0} cycles in CellGov, {run:.0} on the console"
                )
            })
        })
        .collect();
    assert!(misses.is_empty(), "{}", misses.join("\n"));
}

#[test]
fn a_sync_before_six_or_seven_stores_costs_the_console_more_than_cellgov() {
    let (console, cellgov) = (console(), cellgov());
    let cost = |cycles: &[f64], p: usize| {
        let (lines, same_class) = PAIRS[p];
        sync_cost(cycles, lines, same_class)
    };
    assert_known_differences(
        UNDER_PAIRS.map(|p| (p, Side::Under)),
        SYNC_COST_BAND,
        |p| cost(&cellgov, p),
        |p| cost(&console, p),
    );
}

/// A store miss waits for the `dcbf` of a line of its congruence class, so
/// the loop whose second flush covers the stored line takes longer than the
/// loop whose second flush covers another line.
#[test]
fn a_store_miss_waits_for_the_flush_of_a_line_of_its_class() {
    let later = |cycles: &[f64]| cycles[index(1, true, false)] - cycles[index(1, false, false)];
    let console = console();
    // Half of the console's wait, which no model constant sets.
    let wait = later(&console) / 2.0;
    assert!(
        wait > PPU_DCBF_MISS_SYNC_CYCLES as f64 / 4.0,
        "the capture's wait {wait:.0}"
    );
    for (who, cycles) in [("console", console), ("CellGov", cellgov())] {
        let (same, other) = (
            cycles[index(1, true, false)],
            cycles[index(1, false, false)],
        );
        assert!(
            same - other > wait,
            "{who}: a store miss after the flush of its own line takes {:.0} cycles more than \
             after the flush of another line",
            same - other,
        );
    }
}

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.20;

#[test]
fn each_loop_comes_within_the_band_of_the_console() {
    let (console, cellgov) = (console(), cellgov());
    assert_loops_within_band(0..CASES.len(), BAND, |k| cellgov[k], |k| console[k]);
}
