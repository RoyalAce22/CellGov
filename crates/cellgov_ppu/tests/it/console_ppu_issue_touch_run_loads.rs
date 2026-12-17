//! CellGov's PPU timing against the `ppu_issue_touch_run_loads` console
//! capture. Each body takes the next 16 KB step of an 8 MB ring, sends
//! touches in a row to the step's first lines, and runs a chain of 800
//! dependent `mulld`:
//!
//! - bodies 0 to 2: 0, 32 and 128 touches;
//! - bodies 3 to 8: 128 touches, then a load of line 8, 16, 32, 64, 96
//!   or 127 of the run;
//! - body 9: 32 touches, then a load of line 31;
//! - body 10: 128 touches, then a load of a line the L1 holds;
//! - bodies 11 and 12: 32 and 128 touches, each followed by a load of a
//!   line the L1 holds;
//! - bodies 13 and 14: 8 touches, then 24 and 120 touches, each followed
//!   by a load of the line touched eight touches before.
//!
//! Each load feeds the chain, so the thread waits for it. The capture
//! runs each body in two rounds in opposite orders.

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_long_for, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, MULLD};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_touch_run_loads";

/// The bodies the capture times in each round.
const BODIES: usize = 15;

/// The loops the capture times: each body in 2 rounds.
const LOOPS: usize = 2 * BODIES;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5054_524c;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 10;

/// `add r26, r28, r27`, `addi r27, r27, 16384`,
/// `rlwinm r27, r27, 0, 9, 31`: the pass's 16 KB step of the ring.
const STEP: [u32; 3] = [0x7f5c_da14, 0x3b7b_4000, 0x577b_027e];
/// `dcbt 0, r26`, `addi r26, r26, 128`: a touch of the next line.
const TOUCH: [u32; 2] = [0x7c00_d22c, 0x3b5a_0080];
/// `ld r11, 0(r26)` with no displacement.
const LD_R26: u32 = 0xe97a_0000;
/// `ld r11, 0(r29)`: the line the L1 holds.
const LD_HOT: u32 = 0xe97d_0000;
/// `add r12, r10, r11`: the use of the load that feeds the chain.
const USE: u32 = 0x7d8a_5a14;
/// The `mulld` of the chain that follows the touches.
const CHAIN: usize = 800;

/// Where the replay places the probe's buffer.
const B: u64 = 0x100_0000;
/// The bytes of the probe's buffer.
const B_BYTES: u64 = 8 * 1024 * 1024 + 64 * 1024;
/// Where the replay places the line the L1 holds.
const HOT: u64 = 0x80_0000;

const SEEDS: &[Seed] = &[
    Seed::Gpr(10, 1),
    Seed::Gpr(12, 1),
    Seed::Gpr(15, 1),
    Seed::Gpr(27, 0),
    Seed::Gpr(28, B),
    Seed::Gpr(29, HOT),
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

/// A load of the line `back` lines before `r26`, and its use.
fn touched(back: u32) -> [u32; 2] {
    [LD_R26 | ((128 * back).wrapping_neg() & 0xffff), USE]
}

/// Body `b`, in the probe's order.
fn body(b: usize) -> Vec<u32> {
    let run = |n: usize| TOUCH.repeat(n);
    let hot = [LD_HOT, USE];
    let between = |n: usize, load: &[u32]| [&TOUCH[..], load].concat().repeat(n);
    let pass: Vec<u32> = match b {
        0..=2 => run([0, 32, 128][b]),
        3..=8 => [run(128), touched([120, 112, 96, 64, 32, 1][b - 3]).to_vec()].concat(),
        9 => [run(32), touched(1).to_vec()].concat(),
        10 => [run(128), hot.to_vec()].concat(),
        11 | 12 => between([32, 128][b - 11], &hot),
        13 | 14 => [run(8), between([24, 120][b - 13], &touched(9))].concat(),
        _ => panic!("body {b} is not in the capture"),
    };
    [&STEP[..], &pass, &[MULLD; CHAIN]].concat()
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

/// The passes a replay runs before it times any.
const WARM: u64 = 2;

/// The passes a replay times.
const TIMED: u64 = 4;

/// The bodies whose replay lies outside the console's window, with the
/// signed gap the model stays inside, in cycles an iteration:
/// - 0 and 1: with no touch or 32, CellGov runs the pass 15 and 27
///   cycles under the console.
/// - 3 to 8, 10, 12 and 14: a load waits for the last touch's request.
///   After 128 touches, CellGov sends those requests 70 cycles apart
///   from the first, and the console about 76 apart past the sixth.
///   CellGov runs the pass 260 to 504 cycles under the console.
/// - 9: the load of the last of 32 touched lines waits no longer than
///   its own trip with the ERAT holding its block. CellGov runs the pass
///   10 cycles under the console.
/// - 11 and 13: after 32 touches, CellGov's last request goes later
///   than the console's, and CellGov runs the pass 255 and 176 cycles
///   over the console.
const RESIDUALS: [(usize, f64); 14] = [
    (0, -15.0),
    (1, -27.5),
    (3, -285.0),
    (4, -345.0),
    (5, -270.0),
    (6, -316.0),
    (7, -300.0),
    (8, -505.0),
    (9, -12.0),
    (10, -331.0),
    (11, 255.0),
    (12, -408.0),
    (13, 176.0),
    (14, -260.0),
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
fn a_touch_run_with_loads_replays_within_the_console_s_window_or_on_the_side_its_named_residual_gives(
) {
    assert_within_spread_or_residual(&rows(), &RESIDUALS);
}
