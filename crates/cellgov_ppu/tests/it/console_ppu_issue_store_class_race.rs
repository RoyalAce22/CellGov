//! CellGov's PPU timing against the `ppu_issue_store_class_race` console
//! capture: a pair of store misses in one L2 congruence class right after
//! its lines' flush and `sync`, and shapes around it.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_long_for, Replay, Seed, CLASS_WINDOW_HALF as TELL,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_store_class_race";

/// The payload's words, and its last word when the probe wrote every word.
const WORDS: usize = 66;
const DONE: u64 = 0x5053_4352;

/// The probe's cases: 15 shapes, each with an `lwsync` and a `sync`.
const CASES: usize = 30;

/// The first line every case stores to, in the replay's memory.
const X: u64 = 0x8000;

/// The lines in the probe's operand order: A, A', B and N.
const LINES: [u64; 4] = [X, X + 0x1_0000, X + 0x80, X + 0x200];

/// The value the stores write.
const V: u64 = 0x5354_4F52;

const LWSYNC: u32 = 0x7C20_04AC;
const SYNC: u32 = 0x7C00_04AC;
const NOP: u32 = 0x6000_0000;

/// The dependent `addi` after the barrier.
const CHAIN: usize = 256;

/// The registers that hold A, A', B and N.
const LINE_REGS: [u32; 4] = [8, 7, 6, 5];

/// `dcbf 0,rN` of line `i`.
fn dcbf(i: usize) -> u32 {
    0x7C00_00AC | (LINE_REGS[i] << 11)
}

/// `stw r4,0(rN)` of line `i`.
fn stw(i: usize) -> u32 {
    0x9080_0000 | (LINE_REGS[i] << 16)
}

/// Shape `s`'s flushed lines, the words before its stores, its stored
/// lines and the words after them.
fn shape(s: usize) -> (Vec<usize>, Vec<u32>, Vec<usize>, Vec<u32>) {
    let pair = vec![0, 1];
    match s {
        0 => (pair.clone(), vec![], pair, vec![]),
        1 => (pair.clone(), vec![], pair, vec![NOP; 4]),
        2 => (pair, vec![], vec![0, 1, 3], vec![]),
        3 => (vec![0, 2, 1], vec![], vec![0, 1, 2], vec![]),
        4 => (vec![0, 1, 2], vec![], vec![0, 1, 2], vec![]),
        5..=7 => (pair.clone(), vec![NOP; s - 4], pair, vec![]),
        _ => {
            let n = [32, 64, 96, 128, 160, 192, 256][s - 8];
            // `li r11,0`, then `addi r11,r11,1`.
            let mut pre = vec![0x3960_0000];
            pre.extend(std::iter::repeat_n(0x396B_0001u32, n));
            (pair.clone(), pre, pair, vec![])
        }
    }
}

/// The loop of case `c`.
fn body(c: usize) -> Vec<u32> {
    let (flushed, pre, stored, post) = shape(c / 2);
    let mut words: Vec<u32> = flushed.iter().map(|&i| dcbf(i)).collect();
    words.push(SYNC);
    words.extend(pre);
    words.extend(stored.iter().map(|&i| stw(i)));
    words.extend(post);
    words.push([LWSYNC, SYNC][c % 2]);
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
    seeds.push(Seed::Ring(30, 0x2_0000, 0x1000, false));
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

/// The case of shape `shape` with an `lwsync` (0) or a `sync` (1).
fn case_index(shape: usize, barrier: usize) -> usize {
    2 * shape + barrier
}

/// The shapes: the bare pair, the pair and a store to N, the flushes of
/// A, B, A' and of A, A', B, one to three `nop` before the stores, and the
/// first and last runs of `addi` before them.
const BARE: usize = 0;
const NEVER_FLUSHED: usize = 2;
const SECOND_FLUSH_LAST: usize = 3;
const THIRD_FLUSH_LAST: usize = 4;
const NOPS: [usize; 3] = [5, 6, 7];
const ADDIS: std::ops::RangeInclusive<usize> = 8..=14;

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.20;

/// The largest share for the loops with `addi` before the stores, which
/// time the class window's end.
const ADDI_BAND: f64 = 0.03;

/// The cycles case `c` takes over the bare pair with the same barrier, on
/// the console and in CellGov.
fn over_bare(console: &[f64], model: &[f64], c: usize) -> (f64, f64) {
    let bare = case_index(BARE, c % 2);
    (console[c] - console[bare], model[c] - model[bare])
}

/// Each case's cycles an iteration in CellGov.
fn cellgov_all() -> Vec<f64> {
    (0..CASES).map(cellgov).collect()
}

#[test]
fn each_loop_comes_within_the_band_of_the_console() {
    let (console, model) = (console(), cellgov_all());
    assert_loops_within_band(0..CASES, BAND, |c| model[c], |c| console[c]);
}

#[test]
fn the_class_window_ends_where_the_consoles_does_after_addi_before_the_stores_in_the_sync_loops() {
    let (console, model) = (console(), cellgov_all());
    let synced = ADDIS.map(|shape| case_index(shape, 1));
    assert_loops_within_band(synced, ADDI_BAND, |c| model[c], |c| console[c]);
}

#[test]
fn a_pair_runs_fast_when_its_second_flush_is_the_last_before_the_sync() {
    let (console, model) = (console(), cellgov_all());
    for barrier in 0..2 {
        let (fast_console, fast_model) =
            over_bare(&console, &model, case_index(SECOND_FLUSH_LAST, barrier));
        let (slow_console, slow_model) =
            over_bare(&console, &model, case_index(THIRD_FLUSH_LAST, barrier));
        assert!(
            fast_console < TELL && fast_model < TELL,
            "barrier {barrier}: a flush of A, B, A' adds {fast_console:.0} cycles on the \
             console, {fast_model:.0} in CellGov"
        );
        assert!(
            slow_console > TELL && slow_model > TELL,
            "barrier {barrier}: a flush of A, A', B adds {slow_console:.0} cycles on the \
             console, {slow_model:.0} in CellGov"
        );
    }
}

#[test]
fn a_pair_behind_two_nops_still_takes_the_class_and_behind_three_does_not_in_the_lwsync_loops() {
    let (console, model) = (console(), cellgov_all());
    let rows = [(NOPS[0], false), (NOPS[1], false), (NOPS[2], true)];
    for (shape, slow) in rows {
        let c = case_index(shape, 0);
        let (on_console, in_model) = over_bare(&console, &model, c);
        assert_eq!(
            (on_console > TELL, in_model > TELL),
            (slow, slow),
            "shape {shape}: {on_console:.0} cycles over the bare pair on the console, \
             {in_model:.0} in CellGov"
        );
    }
}

/// The model's known differences in the `sync` loops:
/// - One or two `nop` before the stores lose the class on the console and
///   win it in CellGov. The edge is one issue cycle earlier than in the
///   `lwsync` loops, and the documents give no event that sets it.
/// - A third store to a line the L2 holds, behind the pair, costs the
///   `sync` 110 cycles on the console and none in CellGov. A third store
///   miss there costs 11, so it is not the class window, and no capture
///   settles what the `sync` waits for.
#[test]
fn the_sync_loops_with_nops_or_a_store_hit_behind_the_pair_stay_fast_in_cellgov_and_not_on_the_console(
) {
    let (console, model) = (console(), cellgov_all());
    for shape in [NOPS[0], NOPS[1], NEVER_FLUSHED] {
        let c = case_index(shape, 1);
        let (on_console, in_model) = over_bare(&console, &model, c);
        assert!(
            on_console > TELL && in_model < TELL,
            "shape {shape}: {on_console:.0} cycles over the bare pair on the console, \
             {in_model:.0} in CellGov"
        );
    }
}
