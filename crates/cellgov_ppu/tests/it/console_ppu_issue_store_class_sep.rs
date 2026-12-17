//! CellGov's PPU timing against the `ppu_issue_store_class_sep` console
//! capture: the `ppu_issue_store_class_queue` loops with nothing, one
//! `mftb`, two `mftb` or four `nop` between the flush's `sync` and the
//! first store.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling, CLASS_WINDOW_HALF as TELL,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_store_class_sep";

/// The payload's words, and its last word when the probe wrote every word.
const WORDS: usize = 54;
const DONE: u64 = 0x5053_5350;

/// The probe's cases: three patterns, four separators, two barriers.
const CASES: usize = 24;

/// The first line every case stores to, in the replay's memory.
const X: u64 = 0x8000;

/// A and A' share an L2 congruence class, and B and B' share another.
const PAIRS: [u64; 4] = [X, X + 0x1_0000, X + 0x80, X + 0x1_0080];

/// The value the stores write.
const V: u64 = 0x5354_4F52;

const LWSYNC: u32 = 0x7C20_04AC;
const SYNC: u32 = 0x7C00_04AC;
const MFTB_R11: u32 = 0x7D6C_42E6;
const NOP: u32 = 0x6000_0000;

/// The dependent `addi` after the barrier.
const CHAIN: usize = 256;

/// The registers that hold the lines, in store order.
const LINE_REGS: [u32; 4] = [8, 7, 6, 5];

/// The separators in the probe's order.
const SEPS: [&[u32]; 4] = [&[], &[MFTB_R11], &[MFTB_R11, MFTB_R11], &[NOP; 4]];

/// The barriers in the probe's order.
const BARRIERS: [u32; 2] = [LWSYNC, SYNC];

/// Case `c` of the probe: the store count, the separator and the barrier.
fn case_of(c: usize) -> (usize, usize, usize) {
    (2 + c / 8, (c % 8) / 2, c % 2)
}

/// `dcbf 0,rN` for each line, `sync`, the separator, `stw r4,0(rN)` for
/// each line, the barrier, [`CHAIN`] times `addi r9,r9,1`, then `bdnz`.
fn body(n: usize, sep: &[u32], barrier: u32) -> Vec<u32> {
    let regs = &LINE_REGS[..n];
    let mut words: Vec<u32> = regs.iter().map(|&r| 0x7C00_00AC | (r << 11)).collect();
    words.push(SYNC);
    words.extend_from_slice(sep);
    words.extend(regs.iter().map(|&r| 0x9080_0000 | (r << 16)));
    words.push(barrier);
    words.extend(std::iter::repeat_n(0x3929_0001u32, CHAIN));
    let back = 4 * words.len() as i32;
    words.push(0x4200_0000 | (back.wrapping_neg() as u32 & 0xFFFC));
    words
}

/// The replay of case `c`.
fn case(c: usize) -> Replay {
    let (n, sep, barrier) = case_of(c);
    let mut seeds = vec![Seed::Gpr(4, V)];
    seeds.extend(
        LINE_REGS
            .iter()
            .zip(PAIRS)
            .map(|(&r, line)| Seed::Gpr(r as usize, line)),
    );
    seeds.push(Seed::Ring(30, 0x2_0000, 0x1000, false));
    Replay {
        loop_index: c,
        words: Box::leak(body(n, SEPS[sep], BARRIERS[barrier]).into_boxed_slice()),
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
    (0..CASES)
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

/// Case `c`'s cycles an iteration in CellGov.
fn cellgov(c: usize) -> f64 {
    replay_beside_for(&case(c), 0, &ALONE, LOOPS).unwrap_or_else(|| panic!("case {c} faults"))
}

/// The case of `stores` stores, separator `sep` and barrier `barrier`.
fn case_index(stores: usize, sep: usize, barrier: usize) -> usize {
    8 * (stores - 2) + 2 * sep + barrier
}

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.20;

#[test]
fn each_loop_comes_within_the_band_of_the_console() {
    let (console, cellgov): (Vec<f64>, Vec<f64>) = (console(), (0..CASES).map(cellgov).collect());
    assert_eq!(console.len(), CASES, "every loop of the probe");
    assert_loops_within_band(0..CASES, BAND, |c| cellgov[c], |c| console[c]);
}

#[test]
fn a_class_pair_stored_right_after_its_flush_runs_over_half_a_class_window_faster_than_after_any_separator(
) {
    let console = console();
    let model: Vec<f64> = (0..CASES).map(cellgov).collect();
    for barrier in 0..BARRIERS.len() {
        let bare = case_index(2, 0, barrier);
        for sep in 1..SEPS.len() {
            let c = case_index(2, sep, barrier);
            let (on_console, in_model) = (console[c] - console[bare], model[c] - model[bare]);
            assert!(
                on_console > TELL && in_model > TELL,
                "case {c}: the separator adds {on_console:.0} cycles on the console, \
                 {in_model:.0} in CellGov"
            );
        }
    }
}

#[test]
fn a_third_store_miss_behind_a_class_pair_after_a_separator_adds_less_than_half_a_class_window() {
    let console = console();
    let model: Vec<f64> = (0..CASES).map(cellgov).collect();
    for barrier in 0..BARRIERS.len() {
        for sep in 1..SEPS.len() {
            let (pair, third) = (case_index(2, sep, barrier), case_index(3, sep, barrier));
            let (on_console, in_model) =
                (console[third] - console[pair], model[third] - model[pair]);
            assert!(
                on_console < TELL && in_model < TELL,
                "case {third}: the third store adds {on_console:.0} cycles on the console, \
                 {in_model:.0} in CellGov"
            );
        }
    }
}
