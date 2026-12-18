//! CellGov's PPU timing against the `ppu_issue_store_class_fill_gap`
//! console capture: a `dcbf` of lines the last iteration's stores filled,
//! a `sync`, and store misses to the lines, after 256 to 2048 dependent
//! `addi`.
//!
//! The console times the flush and the stores; a replay times the whole
//! iteration. The tests compare steps between store sets at one distance,
//! over the sum of both windows.

use crate::console_ppu_issue_timing::{replay_long_for, Replay, Seed, CLASS_WINDOW_HALF as TELL};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_store_class_fill_gap";

/// The payload's words, and the word it ends with when the probe wrote
/// every word.
const WORDS: usize = 83;
const DONE: u64 = 0x5053_4648;

/// The iterations of a run.
const ITER: f64 = 64.0;

/// The first line the stores write, in the replay's memory: past the
/// replay's long loop.
const X: u64 = 0x2_0000;

/// The lines and the registers that hold them: A, A', B, C and E.
const LINE_REGS: [(u32, u64); 5] = [
    (8, X),
    (7, X + 0x1_0000),
    (6, X + 0x80),
    (5, X + 0x100),
    (3, X + 0x180),
];

/// The value the stores write.
const V: u64 = 0x5354_4F52;

const SYNC: u32 = 0x7C00_04AC;
const MFTB_R11: u32 = 0x7D6C_42E6;

/// The store sets in the probe's order, as indexes into [`LINE_REGS`].
const SETS: [&[usize]; 5] = [&[0], &[0, 2], &[0, 1], &[0, 1, 2], &[0, 2, 3, 4]];
const SET_A: usize = 0;
const SET_AA2: usize = 2;
const SET_AA2B: usize = 3;

/// The dependent `addi` before each flush, by the probe's gap index.
const GAPS: [usize; 4] = [256, 512, 1024, 2048];

/// The console's payload as big-endian words.
fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * WORDS);
    let w: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(w[WORDS - 1], DONE, "the probe wrote every word");
    assert_eq!(w[WORDS - 2], 1, "every stored word held");
    assert_eq!(w[WORDS - 3], 8, "eight runs a loop");
    w
}

/// The console's cycles an iteration of both windows of set `m` at gap
/// `d`, in their fastest run.
fn console(w: &[u64], d: usize, m: usize) -> f64 {
    (w[4 * (5 * d + m) + 3] * PPU_CYCLES_PER_TB_TICK) as f64 / ITER
}

/// The probe's iteration of set `m` at gap `d`: the `addi`, the time
/// base, the `dcbf`, a `sync`, the time base, the stores, a `sync`, the
/// time base, then `bdnz`.
fn body(d: usize, m: usize) -> Vec<u32> {
    let regs: Vec<u32> = SETS[m].iter().map(|&i| LINE_REGS[i].0).collect();
    // `addi r9,r9,1`.
    let mut words = vec![0x3929_0001u32; GAPS[d]];
    words.push(MFTB_R11);
    words.extend(regs.iter().map(|&r| 0x7C00_00AC | (r << 11)));
    words.extend([SYNC, MFTB_R11]);
    words.extend(regs.iter().map(|&r| 0x9080_0000 | (r << 16)));
    words.extend([SYNC, MFTB_R11]);
    let back = 4 * words.len() as i32;
    words.push(0x4200_0000 | (back.wrapping_neg() as u32 & 0xFFFC));
    words
}

/// Iterations each replay times, after as many that warm it.
const LOOPS: u64 = 8;

/// CellGov's cycles an iteration of set `m` at gap `d`.
fn cellgov(d: usize, m: usize) -> f64 {
    let mut seeds: Vec<Seed> = LINE_REGS
        .iter()
        .map(|&(r, l)| Seed::Gpr(r as usize, l))
        .collect();
    seeds.extend([Seed::Gpr(4, V), Seed::Ring(30, 0x4_0000, 0x1000, false)]);
    let replay = Replay {
        loop_index: 5 * d + m,
        words: Box::leak(body(d, m).into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    };
    replay_long_for(&replay, LOOPS, LOOPS).unwrap_or_else(|| panic!("gap {d} set {m} faults"))
}

/// The largest share of the console's step that the model's may differ
/// by.
const STEP_BAND: f64 = 0.15;

/// The cycles set `with` takes over set `base` at gap `d`, on the console
/// and in CellGov.
fn step(w: &[u64], d: usize, base: usize, with: usize) -> (f64, f64) {
    (
        console(w, d, with) - console(w, d, base),
        cellgov(d, with) - cellgov(d, base),
    )
}

#[test]
fn a_third_store_miss_behind_a_class_pair_adds_less_than_half_a_class_window_at_every_fill_distance(
) {
    let w = console_words();
    for d in 0..GAPS.len() {
        let (on_console, in_model) = step(&w, d, SET_AA2, SET_AA2B);
        assert!(
            on_console < TELL && in_model < TELL,
            "gap {d}: the third store adds {on_console:.0} cycles on the console, \
             {in_model:.0} in CellGov"
        );
    }
}

#[test]
fn a_class_pair_takes_the_consoles_cycles_over_one_line_at_every_fill_distance() {
    let w = console_words();
    for d in 0..GAPS.len() {
        let (on_console, in_model) = step(&w, d, SET_A, SET_AA2);
        assert!(
            (in_model - on_console).abs() <= STEP_BAND * on_console,
            "gap {d}: the pair adds {on_console:.0} cycles over A on the console, \
             {in_model:.0} in CellGov"
        );
    }
}
