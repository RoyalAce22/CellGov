//! CellGov's PPU timing against the `ppu_issue_touch_miss_wait` console
//! capture. Each body loads an L1-held line H, sends one touch or eight
//! touches of memory lines, and then:
//!
//! - bodies 0 to 7: 0, 32, 128 or 512 independent `addi`, then a load
//!   of an L2 line in another set;
//! - bodies 8 to 11: 0 or 128 `addi`, then a load of a memory line in
//!   another set;
//! - bodies 12 to 15: 0 or 128 `addi`, then a load of an L2 line in the
//!   set of the first touch;
//! - bodies 16 and 17: no load.
//!
//! Each odd body is the even body before it with seven more touches.
//! The capture runs each body in two rounds in opposite orders.
//!
//! After eight touches, the console's pass with a load of an L2 line
//! takes 1681 to 1687 cycles at distance 0, 32 and 128. So the load
//! waits until a fixed cycle; at distance 0 that is about 465 cycles
//! more than a pass with one touch. At distance 512 the pass takes 1761
//! cycles, 23 more than with one touch. A load from memory or in the
//! first touch's set also waits until a fixed cycle. CellGov's load
//! waits for the turn of the last touch that sent a request, and lands
//! 11 to 24 cycles after the console's fixed cycle.

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_long_for, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, MULLD, P};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_touch_miss_wait";

/// The bodies the capture times in each round.
const BODIES: usize = 18;

/// The loops the capture times: each body in 2 rounds.
const LOOPS: usize = 2 * BODIES;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_4c4d;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `add r26, r28, r27`, `addi r27, r27, 8192`,
/// `rlwinm r27, r27, 0, 9, 31`: the pass's 8 KB step of the touch ring.
const STEP: [u32; 3] = [0x7f5c_da14, 0x3b7b_2000, 0x577b_027e];
/// `dcbt r26, r16`; the touch of `r26 + r(16 + k)` adds `k << 11`.
const DCBT: u32 = 0x7c1a_822c;
/// `ldx r11, r12, r14`, `add r12, r10, r11`, `addi r14, r14, 8192`,
/// `rlwinm r14, r14, 0, 15, 31`: the next L2 line of the ring in set 41.
const LQ: [u32; 4] = [0x7d6c_702a, 0x7d8a_5a14, 0x39ce_2000, 0x55ce_03fe];
/// `ld r11, 2176(r26)`, `add r12, r10, r11`: a memory line in set 17.
const LM: [u32; 2] = [0xe97a_0880, 0x7d8a_5a14];
/// `ld r11, -32768(r26)`, `add r12, r10, r11`: the line the first touch
/// brought four passes back, in set 0.
const LR: [u32; 2] = [0xe97a_8000, 0x7d8a_5a14];
/// `addi r9, r8, 1`.
const INDEPENDENT: u32 = 0x3928_0001;
/// `ori 0, 0, 0`.
const NOP: u32 = 0x6000_0000;

/// Where the replay places the probe's two buffers.
const A: u64 = 0x80_0000;
const B: u64 = 0x100_0000;
/// The bytes of the probe's buffer B.
const B_BYTES: u64 = 8 * 1024 * 1024 + 64 * 1024;

const SEEDS: &[Seed] = &[
    Seed::Gpr(8, 0),
    Seed::Gpr(10, A + 640),
    Seed::Gpr(12, A + 640),
    Seed::Gpr(14, 4608),
    Seed::Gpr(15, 1),
    Seed::Gpr(16, 0),
    Seed::Gpr(17, 256),
    Seed::Gpr(18, 512),
    Seed::Gpr(19, 768),
    Seed::Gpr(20, 1024),
    Seed::Gpr(21, 1280),
    Seed::Gpr(22, 1536),
    Seed::Gpr(23, 1792),
    Seed::Gpr(27, 0),
    Seed::Gpr(28, B + 32 * 1024),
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
    assert_eq!(words[2 * LOOPS], 0, "every buffer is 64 KB aligned");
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
    let touches: Vec<u32> = (0..8)
        .map(|k| {
            if b % 2 == 1 || k == 0 {
                DCBT + (k << 11)
            } else {
                NOP
            }
        })
        .collect();
    let distance = match b / 2 {
        1 => 32,
        2 | 5 | 7 => 128,
        3 => 512,
        _ => 0,
    };
    let load: &[u32] = match b / 2 {
        0..=3 => &LQ,
        4 | 5 => &LM,
        6 | 7 => &LR,
        8 => &[],
        _ => panic!("body {b} is not in the capture"),
    };
    [
        &P[..],
        &STEP,
        &touches,
        &vec![INDEPENDENT; distance],
        load,
        &[MULLD; 80],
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

/// The passes a replay runs before it times any. The ring of 16 L2
/// lines is in the L2 after 16 passes.
const WARM: u64 = 32;

/// The passes a replay times.
const TIMED: u64 = 32;

/// The bodies whose replay lies outside the console's window, with the
/// signed gap the model stays inside, in cycles an iteration. Each gap
/// is open work:
/// - 0, 2, 4, 6, 12, 14 and 16: CellGov runs a pass with one touch 4 to
///   12 cycles under the console. The touch does not make the gap. In the
///   `ppu_issue_touch_block_load` capture, the same pass with a `nop` for
///   the touch takes the console 7 cycles more than CellGov, and the
///   touch adds 31 cycles on the console and 32 in CellGov.
/// - 1, 3 and 5: after eight touches, CellGov is 11 to 17 cycles over the
///   console.
/// - 7: eight touches add 23 cycles to the console's pass whose load
///   comes 512 instructions after them. They add none to CellGov's pass,
///   so CellGov is 36 cycles under the console.
/// - 17: eight touches with no load after them add nothing to the pass,
///   and CellGov runs the pass 6 cycles under the console, as with one
///   touch.
/// - 8 and 10: a load from memory whose block the touch put in the data
///   ERAT returns 2 cycles late in CellGov, as in bodies 3 and 8 of the
///   `ppu_issue_touch_block_load` capture.
/// - 9 and 11: after eight touches, CellGov is 16 to 24 cycles over the
///   console with a load from memory. The load waits for no
///   read-and-claim machine, since the touches keep more of them busy
///   than their limit.
/// - 13 and 15: after eight touches, a load in the first touch's set
///   waits for the last touch's turn, and CellGov is 12 cycles over the
///   console, as in 1.
const RESIDUALS: [(usize, f64); 18] = [
    (0, -6.5),
    (1, 11.5),
    (2, -10.0),
    (3, 17.0),
    (4, -8.5),
    (5, 13.5),
    (6, -12.0),
    (7, -36.0),
    (8, 2.0),
    (9, 24.0),
    (10, 2.5),
    (11, 16.5),
    (12, -5.5),
    (13, 13.0),
    (14, -5.0),
    (15, 12.0),
    (16, -6.5),
    (17, -6.5),
];

/// The bodies whose slower round a disturbance slowed, so their window
/// holds the faster round only.
///
/// - 3 and 5: the slower round takes 104 and 109 cycles more than the
///   faster. The rounds of body 1, the same pass at distance 0, lie 3
///   cycles apart.
/// - 8: the rounds lie 6 cycles apart. The same pass in the four rounds
///   of bodies 3 and 8 of the `ppu_issue_touch_block_load` capture lies
///   within 1 cycle of body 8's faster round.
const DISTURBED: [usize; 3] = [3, 5, 8];

/// Each body's spread row: CellGov's cycles, the console's fastest run,
/// and the gap to the slower round's fastest run, or 0 for a body of
/// [`DISTURBED`].
fn rows() -> Vec<SpreadRow> {
    let w = console_words();
    (0..BODIES)
        .map(|b| {
            let (fastest, slower) = console_cycles(&w, b);
            let spread = if DISTURBED.contains(&b) {
                0.0
            } else {
                slower - fastest
            };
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
fn a_load_after_a_burst_of_touches_replays_within_the_console_s_window_or_on_the_side_its_named_residual_gives(
) {
    assert_within_spread_or_residual(&rows(), &RESIDUALS);
}
