//! CellGov's PPU timing against the `ppu_issue_touch_set_run` console
//! capture. Each body takes the next step of an 8 MB ring, 128 KB and one
//! line long, sends N touches in a row, and runs a chain of 800
//! dependent `mulld`:
//!
//! - bodies 0 to 4: N of 0, 8, 9, 12 and 16, to lines 8192 bytes apart,
//!   all in one L1 set;
//! - bodies 5 to 8: N of 8, 9, 12 and 16, to consecutive lines, each in
//!   its own L1 set.
//!
//! The capture runs each body in two rounds in opposite orders.
//!
//! On the console, 9, 12 and 16 touches in one set add about 60, 160 and
//! 340 cycles to the pass of 8 touches in that set. Spread over sets,
//! they add about 350, 420 and 680 to the pass of 8.
//!
//! 64 steps of the ring end 8192 bytes past where they began. So a
//! pass's same-set touches revisit the lines of the pass 64 steps
//! before, which the L2 still holds. In the timed runs, all but one of
//! them find their line in the L2. The capture therefore does not show
//! what a run of touches in one set costs from memory. The replay runs
//! past those 64 passes before it times any, to time the same state.

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_long_for, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, MULLD};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_touch_set_run";

/// The bodies the capture times in each round.
const BODIES: usize = 9;

/// The loops the capture times: each body in 2 rounds.
const LOOPS: usize = 2 * BODIES;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5054_5352;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 10;

/// `add r26, r28, r27`, `addis r27, r27, 2`, `addi r27, r27, 128`,
/// `rlwinm r27, r27, 0, 9, 31`: the pass's step of the ring.
const STEP: [u32; 4] = [0x7f5c_da14, 0x3f7b_0002, 0x3b7b_0080, 0x577b_027e];
/// `dcbt 0, r26`, `addi r26, r26, 8192`: a touch of the next line in
/// the same L1 set.
const SAME_SET: [u32; 2] = [0x7c00_d22c, 0x3b5a_2000];
/// `dcbt 0, r26`, `addi r26, r26, 128`: a touch of the next line.
const NEXT_SET: [u32; 2] = [0x7c00_d22c, 0x3b5a_0080];
/// The `mulld` of the chain that follows the touches.
const CHAIN: usize = 800;

/// Where the replay places the probe's buffer.
const B: u64 = 0x100_0000;
/// The bytes of the probe's buffer.
const B_BYTES: u64 = 8 * 1024 * 1024 + 128 * 1024;

const SEEDS: &[Seed] = &[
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
    let touches = match b {
        0 => vec![],
        1..=4 => SAME_SET.repeat([8, 9, 12, 16][b - 1]),
        5..=8 => NEXT_SET.repeat([8, 9, 12, 16][b - 5]),
        _ => panic!("body {b} is not in the capture"),
    };
    [&STEP[..], &touches, &[MULLD; CHAIN]].concat()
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

/// The passes a replay runs before it times any: past the 64 passes
/// after which a pass's same-set touches revisit lines that an earlier
/// pass left in the L2.
const WARM: u64 = 66;

/// The passes a replay times.
const TIMED: u64 = 4;

/// The bodies whose replay lies outside the console's window, with the
/// signed gap the model stays inside, in cycles an iteration:
/// - 0 to 6 and 8: CellGov runs the pass 5 to 79 cycles under the
///   console.
/// - 7: with 12 touches spread over sets, CellGov runs the pass 55
///   cycles over the console.
const RESIDUALS: [(usize, f64); 9] = [
    (0, -24.5),
    (1, -33.5),
    (2, -55.5),
    (3, -48.0),
    (4, -78.5),
    (5, -62.0),
    (6, -5.0),
    (7, 55.0),
    (8, -42.5),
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
fn a_run_of_touches_in_one_l1_set_replays_within_the_console_s_window_or_on_the_side_its_named_residual_gives(
) {
    assert_within_spread_or_residual(&rows(), &RESIDUALS);
}
