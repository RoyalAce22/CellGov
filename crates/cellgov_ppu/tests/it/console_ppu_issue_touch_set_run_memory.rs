//! CellGov's PPU timing against the `ppu_issue_touch_set_run_memory`
//! console capture. Each body takes the next pass of its ring, sends N
//! touches in a row, and runs a chain of 800 dependent `mulld`:
//!
//! - bodies 0 to 4: N of 0, 8, 9, 12 and 16, to lines 8192 bytes apart,
//!   all in one L1 set;
//! - bodies 5 to 8: N of 8, 9, 12 and 16, to consecutive lines, each in
//!   its own L1 set.
//!
//! Each ring is 32 groups of 128 KB, and no pass touches a line that the
//! L2 still holds. So every touch reaches memory. The capture runs each
//! body in four rounds in alternating orders.
//!
//! On the console, 9, 12 and 16 touches in one set add about 380, 580
//! and 680 cycles to the pass of 8 touches in that set. Spread over
//! sets, they add about 360, 420 and 750 to the pass of 8. So the touches
//! in one set past the eighth do not each hold the thread a memory trip:
//! the ninth adds most of one, and the seven after it about 300 cycles
//! together.

use crate::console_ppu_issue_timing::{
    agreeing, assert_within_spread_or_residual, replay_long_for, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, MULLD};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_MEMORY_LOAD_USE_CYCLES};

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_touch_set_run_memory";

/// The bodies the capture times in each round.
const BODIES: usize = 9;

/// The rounds the capture runs each body in.
const ROUNDS: usize = 4;

/// The loops the capture times.
const LOOPS: usize = ROUNDS * BODIES;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5054_534d;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 10;

/// `rlwinm r26, r27, 11, 10, 14`, `rlwinm r25, r27, 7, 19, 24`,
/// `add r26, r26, r25`, `add r26, r26, r28`, `addi r27, r27, 1`: the
/// pass's first line in the same-set ring.
const SAME_STEP: [u32; 5] = [
    0x577a_5a9c,
    0x5779_3cf0,
    0x7f5a_ca14,
    0x7f5a_e214,
    0x3b7b_0001,
];
/// `rlwinm r26, r27, 11, 10, 14`, `rlwinm r25, r27, 11, 15, 20`,
/// `add r26, r26, r25`, `add r26, r26, r28`, `addi r27, r27, 1`: the
/// pass's first line in the spread ring.
const SPREAD_STEP: [u32; 5] = [
    0x577a_5a9c,
    0x5779_5be8,
    0x7f5a_ca14,
    0x7f5a_e214,
    0x3b7b_0001,
];
/// `dcbt 0, r26`, `addi r26, r26, 8192`: a touch of the next line in
/// the same L1 set.
const SAME_SET: [u32; 2] = [0x7c00_d22c, 0x3b5a_2000];
/// `dcbt 0, r26`, `addi r26, r26, 128`: a touch of the next line.
const NEXT_SET: [u32; 2] = [0x7c00_d22c, 0x3b5a_0080];
/// The `mulld` of the chain that follows the touches.
const CHAIN: usize = 800;

/// Where the replay places the probe's buffer, and its spread ring.
const B: u64 = 0x100_0000;
const SPREAD_RING: u64 = B + 4 * 1024 * 1024;
/// The bytes of the probe's buffer.
const B_BYTES: u64 = 8 * 1024 * 1024;

const SAME_SEEDS: &[Seed] = &[
    Seed::Gpr(12, 1),
    Seed::Gpr(15, 1),
    Seed::Gpr(27, 0),
    Seed::Gpr(28, B),
    // Sizes the replay's memory past B, whose loaded lines stay zero.
    Seed::Ring(30, B + B_BYTES, 64 * 1024, false),
];

const SPREAD_SEEDS: &[Seed] = &[
    Seed::Gpr(12, 1),
    Seed::Gpr(15, 1),
    Seed::Gpr(27, 0),
    Seed::Gpr(28, SPREAD_RING),
    Seed::Ring(30, B + B_BYTES, 64 * 1024, false),
];

/// The console's payload as big-endian words.
fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * (2 * LOOPS + 5));
    let words: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(words[2 * LOOPS + 4], DONE, "the probe wrote every word");
    assert_eq!(
        &words[2 * LOOPS + 1..2 * LOOPS + 4],
        [15, u64::from(ITERATIONS_LOG2), ROUNDS as u64]
    );
    assert_eq!(words[2 * LOOPS], 0, "the buffer is 64 KB aligned");
    words
}

/// Body `b`'s fastest run in each round, in core cycles an iteration.
fn console_cycles(words: &[u64], b: usize) -> [f64; ROUNDS] {
    std::array::from_fn(|r| {
        (words[2 * (BODIES * r + b)] * PPU_CYCLES_PER_TB_TICK) as f64
            / (1u64 << ITERATIONS_LOG2) as f64
    })
}

/// The touches of body `b`.
fn count(b: usize) -> usize {
    match b {
        0 => 0,
        1..=4 => [8, 9, 12, 16][b - 1],
        5..=8 => [8, 9, 12, 16][b - 5],
        _ => panic!("body {b} is not in the capture"),
    }
}

/// Body `b`, in the probe's order.
fn body(b: usize) -> Vec<u32> {
    let (step, touch) = if b <= 4 {
        (SAME_STEP, SAME_SET)
    } else {
        (SPREAD_STEP, NEXT_SET)
    };
    [&step[..], &touch.repeat(count(b)), &[MULLD; CHAIN]].concat()
}

/// CellGov's cycles an iteration for body `b`.
fn cellgov_cycles(b: usize) -> f64 {
    let r = Replay {
        loop_index: b,
        words: looped(&body(b)),
        seeds: if b <= 4 { SAME_SEEDS } else { SPREAD_SEEDS },
    };
    replay_long_for(&r, WARM, TIMED).expect("the loop replays")
}

/// The passes a replay runs before it times any.
const WARM: u64 = 2;

/// The passes a replay times.
const TIMED: u64 = 4;

/// The bodies whose replay lies outside the console's window, with the
/// signed gap the model stays inside, in cycles an iteration:
/// - 0 to 5 and 8: CellGov runs the pass 15 to 118 cycles under the
///   console. With no touch the gap is 15, as in the
///   `ppu_issue_touch_set_run` replay.
/// - 6 and 7: with 9 and 12 touches spread over sets, CellGov runs the
///   pass 9 and 77 cycles over the console.
const RESIDUALS: [(usize, f64); 9] = [
    (0, -15.5),
    (1, -61.5),
    (2, -43.0),
    (3, -118.5),
    (4, -44.5),
    (5, -28.0),
    (6, 9.0),
    (7, 77.0),
    (8, -79.5),
];

/// Each body's spread row: CellGov's cycles, the console's fastest run
/// over the four rounds, and the spread of the rounds that agree
/// ([`agreeing`]).
fn rows() -> Vec<SpreadRow> {
    let w = console_words();
    (0..BODIES)
        .map(|b| {
            let (fastest, spread) = agreeing(&console_cycles(&w, b));
            (
                b,
                cellgov_cycles(b),
                fastest,
                spread,
                tick_per((1u64 << ITERATIONS_LOG2) as f64),
            )
        })
        .collect()
}

#[test]
fn a_run_of_touches_from_memory_in_one_l1_set_replays_within_the_console_s_window_or_on_the_side_its_named_residual_gives(
) {
    assert_within_spread_or_residual(&rows(), &RESIDUALS);
}

#[test]
fn eight_more_touches_from_memory_in_one_l1_set_cost_the_console_and_the_model_less_than_two_memory_trips(
) {
    let w = console_words();
    let console = |b: usize| agreeing(&console_cycles(&w, b)).0;
    let trip = PPU_MEMORY_LOAD_USE_CYCLES as f64;
    for (who, added) in [
        ("console", console(4) - console(1)),
        ("CellGov", cellgov_cycles(4) - cellgov_cycles(1)),
    ] {
        assert!(
            added < 2.0 * trip,
            "{who}: 16 same-set touches add {added:.0} cycles to the pass of 8; one memory \
             trip is {trip:.0}"
        );
    }
}
