//! Replays the `ppu_issue_mfvscr_place` capture for loop placement and store
//! count after `mfvscr`. Loop offsets are relative to a 128-byte boundary.

use crate::console_ppu_issue_timing::{
    assert_known_differences, assert_loops_within_band, replay_at, Replay, Seed, Side, ONE_LINE,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_mfvscr_place";

/// The loops the probe times.
const LOOPS: usize = 16;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_4d50;

/// log2 of each loop's iterations on the console: the probe's `ITER`.
const ITERATIONS_LOG2: u32 = 16;

/// The console's payload as big-endian words.
fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let words: Vec<u64> = observation.memory_regions[0]
        .data
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(words.len(), 2 * LOOPS + 3);
    assert_eq!(words[2 * LOOPS + 2], DONE, "the probe wrote every word");
    assert_eq!(
        (words[2 * LOOPS], words[2 * LOOPS + 1]),
        (5, u64::from(ITERATIONS_LOG2))
    );
    words
}

/// Loop `k`'s fastest run, in core cycles an iteration.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// `mfvscr v3`.
const MFVSCR: u32 = 0x1060_0604;
/// `std r14, 0(r29)` to `std r14, 24(r29)`.
const STD: [u32; 4] = [0xf9dd_0000, 0xf9dd_0008, 0xf9dd_0010, 0xf9dd_0018];
/// `stfd f14, 0(r29)`.
const STFD: u32 = 0xd9dd_0000;
/// `li r3, 1` to `li r10, 1`.
const LI: [u32; 8] = [
    0x3860_0001,
    0x3880_0001,
    0x38a0_0001,
    0x38c0_0001,
    0x38e0_0001,
    0x3900_0001,
    0x3920_0001,
    0x3940_0001,
];

/// `body` closed by its `bdnz`.
fn looped(body: &[u32]) -> &'static [u32] {
    let mut words = body.to_vec();
    let back = (4 * words.len() as u32).wrapping_neg() & 0xfffc;
    words.push(0x4200_0000 | back);
    Box::leak(words.into_boxed_slice())
}

/// `n` `li`, cycling r3 to r10.
fn li(n: usize) -> Vec<u32> {
    LI.iter().copied().cycle().take(n).collect()
}

/// Each loop's body before its `bdnz`, and its offset from a 128-byte
/// boundary, in the probe's order.
fn loops() -> [(Vec<u32>, u64); LOOPS] {
    let held = |n, stores: &[u32]| [&[MFVSCR][..], &li(n), stores].concat();
    [
        (held(16, &[STFD]), 0),
        (held(16, &[STFD]), 32),
        (held(16, &[STFD]), 64),
        (held(16, &[STFD]), 96),
        (held(16, &STD[..1]), 0),
        (held(16, &STD[..1]), 32),
        (held(16, &STD[..1]), 64),
        (held(16, &STD[..1]), 96),
        (held(16, &STD[..2]), 0),
        (held(16, &STD[..3]), 0),
        (held(16, &STD[..4]), 0),
        (held(16, &STD[..2]), 64),
        (held(48, &STD[..1]), 0),
        (held(48, &STD[..1]), 64),
        (held(48, &[STFD]), 0),
        (held(48, &[STFD]), 64),
    ]
}

/// CellGov's cycles an iteration for loop `k`.
fn cellgov_cycles(k: usize) -> f64 {
    let (body, offset) = &loops()[k];
    let r = Replay {
        loop_index: k,
        words: looped(body),
        seeds: &[Seed::Gpr(29, ONE_LINE)],
    };
    replay_at(&r, *offset).expect("the loop replays")
}

/// The share of a loop's fastest console run the model may lie on either
/// side of it.
const BAND: f64 = 0.06;

/// Loops with 48 `li` that CellGov times too quickly.
/// Moving the loop 64 bytes changes the console's `std` time by 14 cycles.
/// The `stfd` time stays near 106 cycles. The `ppu_issue_mffs_far` capture
/// shows a similar model shortfall with 48 `li` alone.
const UNDER: [usize; 4] = [12, 13, 14, 15];

#[test]
fn each_held_loop_lies_within_the_band() {
    let w = console_words();
    let held: Vec<usize> = (0..LOOPS).filter(|k| !UNDER.contains(k)).collect();
    assert_eq!(held.len(), LOOPS - UNDER.len());
    assert_loops_within_band(held, BAND, cellgov_cycles, |k| console_cycles(&w, k));
}

#[test]
fn a_short_loop_costs_the_same_at_each_place_in_its_line() {
    let w = console_words();
    for (who, cycles) in [
        (
            "the console",
            &(|k| console_cycles(&w, k)) as &dyn Fn(usize) -> f64,
        ),
        ("CellGov", &cellgov_cycles),
    ] {
        for first in [0, 4] {
            let all: Vec<f64> = (first..first + 4).map(cycles).collect();
            let (lo, hi) = all
                .iter()
                .fold((f64::MAX, 0.0f64), |(lo, hi), &c| (lo.min(c), hi.max(c)));
            assert!(
                hi - lo < 2.0,
                "{who}: loops {first} to {} take {all:.2?} cycles an iteration",
                first + 3,
            );
        }
    }
}

#[test]
fn each_48_li_loop_is_a_known_difference() {
    let w = console_words();
    let rows = UNDER.map(|k| (k, Side::Under));
    assert_known_differences(rows, BAND, cellgov_cycles, |k| console_cycles(&w, k));
}
