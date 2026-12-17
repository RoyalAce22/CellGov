//! CellGov's PPU timing against the `ppu_issue_store_class_flush_gap`
//! console capture: store misses right after their lines' `dcbf` and
//! `sync` or 2048 dependent `addi` later, with the lines dirty at the
//! `dcbf` or written back with `dcbst` before it.
//!
//! The console times the flush and the stores; a replay times the whole
//! iteration. The tests compare steps between store sets in one shape,
//! over the sum of both windows.

use crate::console_ppu_issue_timing::{replay_long_for, Replay, Seed, CLASS_WINDOW_HALF as TELL};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_store_class_flush_gap";

/// The payload's words, and the word it ends with when the probe wrote
/// every word.
const WORDS: usize = 63;
const DONE: u64 = 0x5053_4647;

/// The iterations of a run.
const ITER: f64 = 64.0;

/// The first line the stores write, in the replay's memory: past the
/// replay's long loop.
const X: u64 = 0x2_0000;

/// The lines and the registers that hold them: A, A', B and C.
const LINE_REGS: [(u32, u64); 4] = [(8, X), (7, X + 0x1_0000), (6, X + 0x80), (5, X + 0x100)];

/// The value the stores write.
const V: u64 = 0x5354_4F52;

const SYNC: u32 = 0x7C00_04AC;
const MFTB_R11: u32 = 0x7D6C_42E6;
/// `addi r9,r9,1`.
const ADDI: u32 = 0x3929_0001;

/// The `addi` of the probe's wait, and of the chain after the stores.
const WAIT: usize = 2048;
const CHAIN: usize = 256;

/// The store sets in the probe's order, as indexes into [`LINE_REGS`].
const SETS: [&[usize]; 5] = [&[0], &[0, 2], &[0, 1], &[0, 1, 2], &[0, 1, 3]];
const SET_AA2: usize = 2;
const SET_AA2B: usize = 3;
const SET_AA2C: usize = 4;

/// The console's payload as big-endian words.
fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * WORDS);
    let w: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    assert_eq!(w[WORDS - 1], DONE, "the probe wrote every word");
    assert_eq!(w[WORDS - 2], 1, "every stored word held");
    assert_eq!(w[WORDS - 3], 8, "eight runs a loop");
    w
}

/// The console's cycles an iteration of both windows of set `m`, with
/// the lines clean when `clean` and the wait before the stores when
/// `gap`, in the fastest run of each window.
fn console(w: &[u64], clean: bool, gap: bool, m: usize) -> f64 {
    let loop_index = 10 * usize::from(clean) + 5 * usize::from(gap) + m;
    let ticks = w[3 * loop_index] + w[3 * loop_index + 2];
    (ticks * PPU_CYCLES_PER_TB_TICK) as f64 / ITER
}

/// The probe's iteration: `dcbst` of every line and a `sync` when
/// `clean`, the wait, the time base, the set's `dcbf`, a `sync`, the wait
/// when `gap`, the time base, the stores, a `sync`, the time base, the
/// chain, then `bdnz`.
fn body(clean: bool, gap: bool, m: usize) -> Vec<u32> {
    let regs: Vec<u32> = SETS[m].iter().map(|&i| LINE_REGS[i].0).collect();
    let mut words = Vec::new();
    if clean {
        words.extend(LINE_REGS.iter().map(|&(r, _)| 0x7C00_006C | (r << 11)));
        words.push(SYNC);
    }
    words.extend(std::iter::repeat_n(ADDI, WAIT));
    words.push(MFTB_R11);
    words.extend(regs.iter().map(|&r| 0x7C00_00AC | (r << 11)));
    words.push(SYNC);
    if gap {
        words.extend(std::iter::repeat_n(ADDI, WAIT));
    }
    words.push(MFTB_R11);
    words.extend(regs.iter().map(|&r| 0x9080_0000 | (r << 16)));
    words.extend([SYNC, MFTB_R11]);
    words.extend(std::iter::repeat_n(ADDI, CHAIN));
    let back = 4 * words.len() as i32;
    words.push(0x4200_0000 | (back.wrapping_neg() as u32 & 0xFFFC));
    words
}

/// Iterations each replay times, after as many that warm it.
const LOOPS: u64 = 4;

/// CellGov's cycles an iteration of set `m` in one shape.
fn cellgov(clean: bool, gap: bool, m: usize) -> f64 {
    let mut seeds: Vec<Seed> = LINE_REGS
        .iter()
        .map(|&(r, l)| Seed::Gpr(r as usize, l))
        .collect();
    seeds.extend([Seed::Gpr(4, V), Seed::Ring(30, 0x4_0000, 0x1000, false)]);
    let replay = Replay {
        loop_index: m,
        words: Box::leak(body(clean, gap, m).into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    };
    replay_long_for(&replay, LOOPS, LOOPS)
        .unwrap_or_else(|| panic!("clean {clean} gap {gap} set {m} faults"))
}

/// The cycles a third store miss in another class takes over the class
/// pair alone, in one shape, on the console and in CellGov, for each of
/// the probe's third lines.
fn third_steps(w: &[u64], clean: bool, gap: bool) -> [(f64, f64); 2] {
    let (console_pair, model_pair) = (
        console(w, clean, gap, SET_AA2),
        cellgov(clean, gap, SET_AA2),
    );
    [SET_AA2B, SET_AA2C].map(|with| {
        (
            console(w, clean, gap, with) - console_pair,
            cellgov(clean, gap, with) - model_pair,
        )
    })
}

#[test]
fn a_third_store_miss_behind_a_class_pair_adds_less_than_half_a_class_window_after_a_wait_or_a_write_back(
) {
    let w = console_words();
    for (clean, gap) in [(false, true), (true, false), (true, true)] {
        for (on_console, in_model) in third_steps(&w, clean, gap) {
            assert!(
                on_console < TELL && in_model < TELL,
                "clean {clean} gap {gap}: the third store adds {on_console:.0} cycles on \
                 the console, {in_model:.0} in CellGov"
            );
        }
    }
}

/// The model's known difference: with the lines dirty at their `dcbf`
/// and the stores right after its `sync`, a third store miss behind the
/// pair adds over 100 cycles on the console, and only the request step
/// in CellGov. The `ppu_issue_store_class_fill_gap` capture's loops of the
/// same shape add 25 to 43, and no capture settles what differs.
#[test]
fn a_third_store_miss_behind_a_dirty_class_pair_right_after_its_flush_adds_less_in_cellgov_than_on_the_console(
) {
    let w = console_words();
    for (on_console, in_model) in third_steps(&w, false, false) {
        assert!(
            on_console > TELL && in_model < TELL,
            "the third store adds {on_console:.0} cycles on the console, {in_model:.0} in \
             CellGov"
        );
    }
}
