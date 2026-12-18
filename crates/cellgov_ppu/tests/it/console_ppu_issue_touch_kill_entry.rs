//! CellGov's PPU timing against the `ppu_issue_touch_kill_entry` console
//! capture. Each body takes the next 16 KB step of an 8 MB ring, sends 8
//! touches in a row to the step's first lines, and runs a chain of 800
//! dependent `mulld`. Between the touches and the chain:
//!
//! - bodies 0 and 1: nothing;
//! - bodies 2 and 3: a `dcbf` of the first touched line;
//! - bodies 4 and 5: a load of the first touched line;
//! - bodies 6 and 7: a `dcbf` of a line no touch brings;
//! - bodies 8 and 9: a load of a line no touch brings.
//!
//! Each odd body then sends a ninth touch. No body uses the loaded
//! register. The capture runs each body in two rounds in opposite orders.

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_long_for, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, MULLD};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_touch_kill_entry";

/// The bodies the capture times in each round.
const BODIES: usize = 10;

/// The loops the capture times: each body in 2 rounds.
const LOOPS: usize = 2 * BODIES;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5054_4B45;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 10;

/// `add r26, r28, r27`, `addi r27, r27, 16384`,
/// `rlwinm r27, r27, 0, 9, 31`: the pass's 16 KB step of the ring.
const STEP: [u32; 3] = [0x7f5c_da14, 0x3b7b_4000, 0x577b_027e];
/// `dcbt 0, r26`, `addi r26, r26, 128`: a touch of the next line.
const TOUCH: [u32; 2] = [0x7c00_d22c, 0x3b5a_0080];
/// `addi r25, r26, -1024`: the first touched line, after 8 touches.
const FIRST: u32 = 0x3b3a_fc00;
/// `addi r25, r26, 4096`: line 40 of the step, which no touch brings.
const UNTOUCHED: u32 = 0x3b3a_1000;
/// `dcbf 0, r25`.
const DCBF: u32 = 0x7c00_c8ac;
/// `ld r11, 0(r25)`.
const LD: u32 = 0xe979_0000;
/// The `mulld` of the chain that follows the touches.
const CHAIN: usize = 800;

/// Where the replay places the probe's buffer.
const B: u64 = 0x100_0000;
/// The bytes of the probe's buffer.
const B_BYTES: u64 = 8 * 1024 * 1024 + 64 * 1024;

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

/// Body `b`, in the probe's order.
fn body(b: usize) -> Vec<u32> {
    let between: &[u32] = match b / 2 {
        0 => &[FIRST],
        1 => &[FIRST, DCBF],
        2 => &[FIRST, LD],
        3 => &[UNTOUCHED, DCBF],
        4 => &[UNTOUCHED, LD],
        _ => panic!("body {b} is not in the capture"),
    };
    let ninth = if b % 2 == 1 { TOUCH.to_vec() } else { vec![] };
    [
        &STEP[..],
        &TOUCH.repeat(8),
        between,
        &ninth,
        &vec![MULLD; CHAIN],
    ]
    .concat()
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
/// - 0 to 3, 6 and 7: CellGov runs the pass 7 to 89 cycles under the
///   console. A ninth touch adds about 400 cycles in CellGov and 351 on
///   the console, and after a `dcbf` of the first touched line it adds
///   394 and 424, so the `dcbf` frees no queue entry in either.
/// - 4 and 8: a load that misses the L1 after the 8 touches adds about
///   306 and 347 cycles to the console's pass, though nothing uses its
///   result. It adds 5 and 31 to CellGov's, which delays only the result.
///   CellGov runs the pass about 384 and 399 cycles under the console.
/// - 5 and 9: CellGov runs the pass about 38 and 28 cycles under the
///   console only because two errors cancel:
///   - CellGov lacks the console's hold on the load, as in 4 and 8.
///   - After the load, the ninth touch adds 394 and 368 cycles in
///     CellGov but 47 and -3 on the console, which takes no full-queue
///     hold for it.
const RESIDUALS: [(usize, f64); 10] = [
    (0, -83.0),
    (1, -35.5),
    (2, -27.5),
    (3, -57.5),
    (4, -384.5),
    (5, -38.0),
    (6, -89.0),
    (7, -7.0),
    (8, -399.5),
    (9, -28.0),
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
fn a_ninth_touch_after_a_kill_of_a_touched_line_replays_within_the_console_s_window_or_on_the_side_its_named_residual_gives(
) {
    assert_within_spread_or_residual(&rows(), &RESIDUALS);
}
