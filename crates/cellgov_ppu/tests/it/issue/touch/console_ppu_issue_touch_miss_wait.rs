//! Checks the `ppu_issue_touch_miss_wait` console capture for waits on a
//! load after cache touches. Each odd body adds seven touches to the
//! preceding even body. The two rounds use opposite orders.
//!
//! After eight touches and an L2 load, the console takes 1681 to 1687
//! cycles with 0, 32 or 128 intervening `addi`. At 512 instructions, it
//! takes 23 cycles more than the control with one touch. A load from
//! memory or in the first touch's set also waits until a fixed cycle.
//! CellGov waits for the last touch to send a request and runs 11 to 24
//! cycles later than the console's fixed cycle.

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_long_for, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, MULLD, P};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

const PROBE: &str = "ppu_issue_touch_miss_wait";

const BODIES: usize = 18;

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
const INDEPENDENT: u32 = 0x3928_0001;
const NOP: u32 = 0x6000_0000;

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
    assert_eq!(words[2 * LOOPS], 0, "every buffer is 64 KB aligned");
    words
}

/// Fastest run per round, faster first, in core cycles per iteration.
fn console_cycles(words: &[u64], b: usize) -> (f64, f64) {
    let per =
        |ticks: u64| (ticks * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64;
    let (r0, r1) = (per(words[2 * b]), per(words[2 * (BODIES + b)]));
    (r0.min(r1), r0.max(r1))
}

/// Bodies in console payload order.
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

fn cellgov_cycles(b: usize) -> f64 {
    let r = Replay {
        loop_index: b,
        words: looped(&body(b)),
        seeds: SEEDS,
    };
    replay_long_for(&r, WARM, TIMED).expect("the loop replays")
}

/// Warmup passes. The 16-line ring reaches L2 after 16 passes.
const WARM: u64 = 32;

const TIMED: u64 = 32;

/// Signed residual bounds in cycles per iteration.
///
/// - Bodies 0, 2, 4, 6, 12, 14 and 16: CellGov is 4 to 12 cycles faster.
///   In `ppu_issue_touch_block_load`, replacing the touch with `nop`
///   preserves a 7-cycle gap. The touch adds 31 cycles on the console
///   and 32 in CellGov.
/// - Bodies 1, 3 and 5: CellGov takes 11 to 17 extra cycles after eight touches.
/// - Body 7: eight touches add 23 cycles on the console and zero in CellGov
///   when the load comes 512 instructions later.
/// - Body 17: eight touches add no time without a later load.
/// - Bodies 8 and 10: the load from memory returns 2 cycles late in CellGov,
///   as in bodies 3 and 8 of `ppu_issue_touch_block_load`.
/// - Bodies 9 and 11: a load from memory after eight touches takes 16 to
///   24 extra cycles in CellGov. The touches keep more read-and-claim
///   machines busy than their limit, so the load takes the machine that the
///   limit leaves free and waits for none.
/// - Bodies 13 and 15: a load in the first touch's set waits for the last
///   touch. CellGov takes 12 extra cycles, as in body 1.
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

/// Bodies whose spread includes only the faster round.
///
/// - Bodies 3 and 5: the slower round takes 104 or 109 cycles more.
///   Body 1, with no intervening instructions, differs by 3 cycles.
/// - Body 8: the rounds differ by 6 cycles. All four rounds of the
///   corresponding `ppu_issue_touch_block_load` bodies 3 and 8 are
///   within 1 cycle of body 8's faster round.
const DISTURBED: [usize; 3] = [3, 5, 8];

/// Spread rows use the fastest round and the gap to the slower round.
/// Bodies in [`DISTURBED`] use a gap of zero.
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
