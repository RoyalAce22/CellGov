//! CellGov's PPU timing against the `ppu_issue_store_class_flush_count`
//! console capture: a pair of store misses in one L2 congruence class right
//! after its lines' flush and `sync`, behind many `dcbf`, a `dcbf` behind
//! the pair, a third `dcbf` of its class, and an `lwsync` in place of the
//! `sync`.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_long_for, Replay, Seed, CLASS_WINDOW_HALF as TELL,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_store_class_flush_count";

/// The payload's words, and its last word when the probe wrote every word.
const WORDS: usize = 22;
const DONE: u64 = 0x5053_4643;

/// The probe's shapes, one case each.
const CASES: usize = 8;

/// The first line every case stores to, in the replay's memory.
const X: u64 = 0x8000;

/// The lines in the probe's operand order: A, A', B, A'' and O1 to O6.
const LINES: [u64; 10] = [
    X,
    X + 0x1_0000,
    X + 0x80,
    X + 0x2_0000,
    X + 0x100,
    X + 0x180,
    X + 0x200,
    X + 0x280,
    X + 0x300,
    X + 0x380,
];

/// The registers that hold those lines.
const LINE_REGS: [u32; 10] = [8, 7, 6, 5, 14, 15, 16, 17, 18, 19];

/// The value the stores write.
const V: u64 = 0x5354_4F52;

const LWSYNC: u32 = 0x7C20_04AC;
const SYNC: u32 = 0x7C00_04AC;

/// The dependent `addi` after the barrier.
const CHAIN: usize = 256;

/// `dcbf 0,rN` of line `i`.
fn dcbf(i: usize) -> u32 {
    0x7C00_00AC | (LINE_REGS[i] << 11)
}

/// `stw r4,0(rN)` of line `i`.
fn stw(i: usize) -> u32 {
    0x9080_0000 | (LINE_REGS[i] << 16)
}

/// Line indexes: A, A', B, A'' and the six lines of other classes.
const A: usize = 0;
const A2: usize = 1;
const B: usize = 2;
const A3: usize = 3;
const OTHERS: [usize; 6] = [4, 5, 6, 7, 8, 9];

/// The shapes' names, in the probe's order.
const BARE: usize = 0;
const MANY_PAIR_LAST: usize = 1;
const MANY_NO_PAIR: usize = 2;
const MANY_B_LAST: usize = 3;
const MANY_B_BETWEEN: usize = 4;
const THIRD_OF_CLASS: usize = 5;
const B_LAST: usize = 6;
const LWSYNC_SHAPE: usize = 7;

/// Shape `s`'s flushed lines, the barrier behind them and its stored lines.
fn shape(s: usize) -> (Vec<usize>, u32, Vec<usize>) {
    let others = OTHERS.to_vec();
    let with = |head: &[usize], tail: &[usize]| [head, tail].concat();
    match s {
        BARE => (vec![A, A2], SYNC, vec![A, A2]),
        MANY_PAIR_LAST => (with(&others, &[A, A2]), SYNC, with(&[A, A2], &others)),
        MANY_NO_PAIR => (others.clone(), SYNC, others),
        MANY_B_LAST => (with(&others, &[A, A2, B]), SYNC, with(&[A, A2, B], &others)),
        MANY_B_BETWEEN => (with(&others, &[A, B, A2]), SYNC, with(&[A, A2, B], &others)),
        THIRD_OF_CLASS => (vec![A, A2, A3], SYNC, vec![A, A2, A3]),
        B_LAST => (vec![A, A2, B], SYNC, vec![A, A2, B]),
        LWSYNC_SHAPE => (vec![A, A2], LWSYNC, vec![A, A2]),
        _ => unreachable!("shape {s}"),
    }
}

/// The loop of case `c`.
fn body(c: usize) -> Vec<u32> {
    let (flushed, barrier, stored) = shape(c);
    let mut words: Vec<u32> = flushed.iter().map(|&i| dcbf(i)).collect();
    words.push(barrier);
    words.extend(stored.iter().map(|&i| stw(i)));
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

/// Each case's cycles an iteration in CellGov.
fn cellgov_all() -> Vec<f64> {
    (0..CASES).map(cellgov).collect()
}

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.20;

#[test]
fn each_loop_with_a_sync_comes_within_the_band_of_the_console() {
    let (console, model) = (console(), cellgov_all());
    let synced = (0..CASES).filter(|&c| c != LWSYNC_SHAPE);
    assert_loops_within_band(synced, BAND, |c| model[c], |c| console[c]);
}

/// Behind six `dcbf` of other classes, the pair still takes its class
/// first when its second `dcbf` is the last one before the `sync`, and
/// waits for it when a `dcbf` of another class follows.
#[test]
fn a_pair_behind_six_other_flushes_takes_the_class_only_when_its_second_flush_is_last() {
    let (console, model) = (console(), cellgov_all());
    for (name, c, m) in [("console", &console, 0), ("CellGov", &model, 1)] {
        let fast = c[MANY_B_BETWEEN] - c[MANY_PAIR_LAST];
        let slow = c[MANY_B_LAST] - c[MANY_PAIR_LAST];
        assert!(
            fast.abs() < TELL && slow > TELL,
            "{name} ({m}): a flush of A, B, A' adds {fast:.0} cycles over A, A', and A, A', B \
             adds {slow:.0}, after six other flushes"
        );
    }
}

/// With no other flush, a `dcbf` of another class behind the pair costs
/// the window.
#[test]
fn a_pair_with_a_flush_of_another_class_behind_it_waits_for_the_class() {
    let (console, model) = (console(), cellgov_all());
    for (name, c) in [("console", &console), ("CellGov", &model)] {
        let slow = c[B_LAST] - c[BARE];
        assert!(
            slow > TELL,
            "{name}: a flush of A, A', B adds {slow:.0} cycles over the bare pair"
        );
    }
}

/// The model's known difference in the `lwsync` loop. The console's loop
/// costs as much as the `sync` loop, 1139 cycles an iteration against
/// 1142, so the `lwsync` waits for the flushes' write-back as a `sync`
/// does. CellGov's `lwsync` waits for none of it and runs the loop in 633.
#[test]
fn the_lwsync_loop_costs_the_console_as_much_as_the_sync_loop_and_cellgov_far_less() {
    let (console, model) = (console(), cellgov_all());
    let on_console = console[LWSYNC_SHAPE] - model[LWSYNC_SHAPE];
    assert!(
        (console[LWSYNC_SHAPE] - console[BARE]).abs() < TELL && on_console > 400.0,
        "the console's lwsync loop takes {:.0} cycles an iteration and its sync loop {:.0}; \
         CellGov's lwsync loop takes {:.0}",
        console[LWSYNC_SHAPE],
        console[BARE],
        model[LWSYNC_SHAPE]
    );
}
