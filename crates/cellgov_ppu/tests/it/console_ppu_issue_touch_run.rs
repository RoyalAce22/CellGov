//! CellGov's PPU timing against the `ppu_issue_touch_run` console
//! capture. Each body takes the next 16 KB step of an 8 MB ring, sends
//! N touches in a row to the step's first N lines, and runs a chain of
//! 800 dependent `mulld`:
//!
//! - bodies 0 to 9: N of 0, 4, 8, 10, 12, 16, 24, 32, 64 and 128;
//! - bodies 10 to 12: N of 8, 32 and 128, then a load of the last
//!   touched line that the next pass's chain waits for.
//!
//! The capture runs each body in two rounds in opposite orders.
//!
//! On the console, 8 touches add less than 100 cycles to the pass, and
//! 10 touches about 370 more: the ninth touch waits for a free entry
//! until the first touch's line arrives. CellGov's touch waits for the line of
//! the touch [`PPU_TOUCH_QUEUE_ENTRIES`] touches back.
//!
//! [`PPU_TOUCH_QUEUE_ENTRIES`]: cellgov_ps3_abi::hw::ppu_issue::PPU_TOUCH_QUEUE_ENTRIES

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_long_for, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, MULLD};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_touch_run";

/// The bodies the capture times in each round.
const BODIES: usize = 13;

/// The loops the capture times: each body in 2 rounds.
const LOOPS: usize = 2 * BODIES;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_5452;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 10;

/// `add r26, r28, r27`, `addi r27, r27, 16384`,
/// `rlwinm r27, r27, 0, 9, 31`: the pass's 16 KB step of the ring.
const STEP: [u32; 3] = [0x7f5c_da14, 0x3b7b_4000, 0x577b_027e];
/// `dcbt 0, r26`, `addi r26, r26, 128`: a touch of the next line.
const TOUCH: [u32; 2] = [0x7c00_d22c, 0x3b5a_0080];
/// `ld r11, -128(r26)`, `add r12, r10, r11`: the last touched line.
const LAST: [u32; 2] = [0xe97a_ff80, 0x7d8a_5a14];
/// The `mulld` of the chain that follows the touches.
const CHAIN: usize = 800;

/// Where the replay places the probe's buffer.
const B: u64 = 0x100_0000;
/// The bytes of the probe's buffer.
const B_BYTES: u64 = 8 * 1024 * 1024 + 64 * 1024;

const SEEDS: &[Seed] = &[
    Seed::Gpr(10, 1),
    Seed::Gpr(12, 1),
    Seed::Gpr(15, 1),
    Seed::Gpr(27, 0),
    Seed::Gpr(28, B),
    // Sizes the replay's memory past B, whose loaded lines stay zero.
    Seed::Ring(30, B + B_BYTES, 64 * 1024, false),
];

/// The console's payload as big-endian words.
fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * (2 * LOOPS + 4));
    let words: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    assert_eq!(words[2 * LOOPS + 3], DONE, "the probe wrote every word");
    assert_eq!(
        (words[2 * LOOPS + 1], words[2 * LOOPS + 2]),
        (9, u64::from(ITERATIONS_LOG2))
    );
    assert_eq!(words[2 * LOOPS], 0, "the buffer is 64 KB aligned");
    words
}

/// Body `b`'s fastest run in each round, faster first, in core cycles an
/// iteration.
fn console_cycles(words: &[u64], b: usize) -> (f64, f64) {
    let per =
        |ticks: u64| (ticks * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64;
    let (r0, r1) = (per(words[2 * b]), per(words[2 * (BODIES + b)]));
    (r0.min(r1), r0.max(r1))
}

/// Body `b`, in the probe's order.
fn body(b: usize) -> Vec<u32> {
    let (touches, last): (usize, &[u32]) = match b {
        0..=9 => ([0, 4, 8, 10, 12, 16, 24, 32, 64, 128][b], &[]),
        10..=12 => ([8, 32, 128][b - 10], &LAST),
        _ => panic!("body {b} is not in the capture"),
    };
    [&STEP[..], &TOUCH.repeat(touches), &[MULLD; CHAIN], last].concat()
}

/// CellGov's cycles an iteration for body `b`.
fn cellgov_cycles(b: usize) -> f64 {
    let r = Replay {
        loop_index: b,
        words: looped(&body(b)),
        seeds: SEEDS,
    };
    replay_long_for(&r, WARM, TIMED).expect("the loop replays")
}

/// The passes a replay runs before it times any. Every touch of a pass
/// returns within its chain, so each pass starts with no touch on its
/// way.
const WARM: u64 = 2;

/// The passes a replay times.
const TIMED: u64 = 4;

/// The bodies whose replay lies outside the console's window, with the
/// signed gap the model stays inside, in cycles an iteration. Each gap
/// is open work:
/// - 0 to 2: with 8 touches or fewer, CellGov runs the pass 7 to 19
///   cycles under the console.
/// - 3 to 9 and 11: past the eighth touch, each touch costs CellGov
///   about 70 cycles, the interval of its requests to memory. It costs
///   the console about 44.
/// - 10: after 8 touches, CellGov's pass with the load of the last
///   touched line runs 4 cycles over the console. Each touch's address
///   waits for the `addi` that forms it.
/// - 12: after 128 touches, the console's load of the last touched line
///   adds about 3950 cycles to the pass. CellGov's load hits the L1.
const RESIDUALS: [(usize, f64); 13] = [
    (0, -12.5),
    (1, -18.5),
    (2, -7.0),
    (3, 75.5),
    (4, 166.0),
    (5, 178.0),
    (6, 395.5),
    (7, 441.5),
    (8, 1742.0),
    (9, 3394.0),
    (10, 4.0),
    (11, 175.5),
    (12, -545.5),
];

/// Each body's spread row: CellGov's cycles, the console's fastest run,
/// and the gap to the slower round's fastest run.
fn rows() -> Vec<SpreadRow> {
    let w = console_words();
    (0..BODIES)
        .map(|b| {
            let (fastest, slower) = console_cycles(&w, b);
            (
                b,
                cellgov_cycles(b),
                fastest,
                slower - fastest,
                tick_per((1u64 << ITERATIONS_LOG2) as f64),
            )
        })
        .collect()
}

#[test]
fn a_run_of_touches_replays_within_the_console_s_window_or_on_the_side_its_named_residual_gives() {
    assert_within_spread_or_residual(&rows(), &RESIDUALS);
}
