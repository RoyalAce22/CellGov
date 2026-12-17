//! CellGov's PPU timing against the `ppu_issue_store_class_barrier_kind`
//! console capture: stores to a pair of lines in one L2 congruence class and
//! a line of the next, after their `dcbf` and a `sync`, an `lwsync`, an
//! `eieio` or no barrier.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_long_for, Replay, Seed, CLASS_WINDOW_HALF as TELL,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_store_class_barrier_kind";

/// The payload's words, and its last word when the probe wrote every word.
const WORDS: usize = 14;
const DONE: u64 = 0x5053_424B;

/// The probe's cases: a `sync`, an `lwsync`, an `eieio` and no barrier.
const CASES: usize = 4;
const SYNC_CASE: usize = 0;
const LWSYNC_CASE: usize = 1;
const EIEIO_CASE: usize = 2;
const NONE_CASE: usize = 3;

/// The barrier words of the cases, and none.
const BARRIERS: [Option<u32>; CASES] = [
    Some(0x7C00_04AC),
    Some(0x7C20_04AC),
    Some(0x7C00_06AC),
    None,
];
const LWSYNC: u32 = 0x7C20_04AC;

/// The first line every case stores to, in the replay's memory.
const X: u64 = 0x8000;

/// A, A' and B in the probe's operand order, and the registers that hold them.
const LINES: [u64; 3] = [X, X + 0x1_0000, X + 0x80];
const LINE_REGS: [u32; 3] = [8, 7, 6];

/// The value the stores write.
const V: u64 = 0x5354_4F52;

/// The dependent `addi` after the loop's `lwsync`.
const CHAIN: usize = 256;

/// `dcbf 0,rN` of line `i`.
fn dcbf(i: usize) -> u32 {
    0x7C00_00AC | (LINE_REGS[i] << 11)
}

/// `stw r4,0(rN)` of line `i`.
fn stw(i: usize) -> u32 {
    0x9080_0000 | (LINE_REGS[i] << 16)
}

/// The loop of case `c`.
fn body(c: usize) -> Vec<u32> {
    let mut words: Vec<u32> = (0..3).map(dcbf).collect();
    words.extend(BARRIERS[c]);
    words.extend((0..3).map(stw));
    words.push(LWSYNC);
    words.extend(std::iter::repeat_n(0x3929_0001u32, CHAIN));
    let back = 4 * words.len() as i32;
    words.push(0x4200_0000 | (back.wrapping_neg() as u32 & 0xFFFC));
    words
}

/// The replay of case `c`.
fn case(c: usize) -> Replay {
    let mut seeds = vec![Seed::Gpr(4, V)];
    seeds.extend(
        LINE_REGS
            .iter()
            .zip(LINES)
            .map(|(&r, line)| Seed::Gpr(r as usize, line)),
    );
    seeds.push(Seed::Ring(30, 0x4_0000, 0x1000, false));
    Replay {
        loop_index: c,
        words: Box::leak(body(c).into_boxed_slice()),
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

/// Iterations each replay times, after as many that warm it.
const LOOPS: u64 = 8;

/// Case `c`'s cycles an iteration in CellGov.
fn cellgov(c: usize) -> f64 {
    replay_long_for(&case(c), LOOPS, LOOPS).unwrap_or_else(|| panic!("case {c} faults"))
}

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.20;

#[test]
fn the_sync_loop_comes_within_the_band_of_the_console() {
    let console = console();
    assert_loops_within_band([SYNC_CASE], BAND, cellgov, |c| console[c]);
}

/// Only a `sync` between the flushes and the stores makes the pair wait
/// for its class: on the console an `lwsync`, an `eieio` or nothing leaves
/// the loop 160 cycles an iteration below the `sync` loop. CellGov's
/// loops without a `sync` differ from the console's by far more than the
/// window (below), so the model's side of this claim is the table test
/// `class_window_tests` in `store_queue.rs`.
#[test]
fn on_the_console_only_a_sync_between_the_flushes_and_the_stores_closes_the_class() {
    let console = console();
    let over = |case: usize| console[case] - console[NONE_CASE];
    assert!(
        over(SYNC_CASE) > TELL && over(LWSYNC_CASE).abs() < TELL && over(EIEIO_CASE).abs() < TELL,
        "console: over no barrier a sync adds {:.0} cycles an iteration, an lwsync {:.0} and an \
         eieio {:.0}",
        over(SYNC_CASE),
        over(LWSYNC_CASE),
        over(EIEIO_CASE)
    );
}

/// The model's known difference in the loops without a `sync`. The three
/// flushes and stores cost the console about 1170 cycles an iteration with
/// an `lwsync`, an `eieio` or no barrier between them, and CellGov 580 to
/// 640. The console's loops are no cheaper than its `sync` loop less the
/// class window, so what they wait for is not the `sync`.
#[test]
fn the_loops_without_a_sync_cost_the_console_over_400_cycles_an_iteration_more_than_cellgov() {
    let console = console();
    for c in [LWSYNC_CASE, EIEIO_CASE, NONE_CASE] {
        let model = cellgov(c);
        assert!(
            console[c] > model + 400.0,
            "case {c}: the console takes {:.0} cycles an iteration, CellGov {model:.0}",
            console[c]
        );
    }
}
