//! CellGov's PPU timing against the `ppu_issue_touch_run` console capture.
//!
//! On the console, eight touches add less than 100 cycles to the pass.
//! Ten add about 370 more. The ninth waits for the first line to arrive.
//! Each subsequent touch adds about [`PPU_TOUCH_FULL_INTERVAL_CYCLES`].
//!
//! [`PPU_TOUCH_FULL_INTERVAL_CYCLES`]: cellgov_ps3_abi::hw::ppu_issue::PPU_TOUCH_FULL_INTERVAL_CYCLES

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_long_for, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, MULLD};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

const PROBE: &str = "ppu_issue_touch_run";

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

fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * (2 * LOOPS + 4));
    let words: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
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

/// The multiply chain drains every touch before the next pass.
const WARM: u64 = 2;

const TIMED: u64 = 4;

/// Signed error bounds outside the console's spread, in cycles per iteration.
/// In bodies 11 and 12, CellGov's load waits as long as a load immediately
/// after the run. The console's load adds about 280 and 3950 cycles.
const RESIDUALS: [(usize, f64); 11] = [
    (0, -12.5),
    (1, -27.5),
    (2, -28.0),
    (3, 50.0),
    (4, 85.0),
    (5, -20.0),
    (6, -27.0),
    (7, -205.0),
    (10, -17.5),
    (11, 282.0),
    (12, -437.5),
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
