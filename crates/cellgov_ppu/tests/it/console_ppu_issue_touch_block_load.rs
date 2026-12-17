//! CellGov's PPU timing against the `ppu_issue_touch_block_load` console
//! capture. Each body loads an L1-held line H, steps an 8 KB ring of
//! memory blocks, sends a `nop`, a touch or a `dcbz` of line 0 of the
//! step's block, and then:
//!
//! - bodies 0, 1 and 5: no load;
//! - bodies 2, 3 and 4: a load of line 17 of the step's block, which
//!   reaches memory;
//! - bodies 6 and 7: a load of an L2 line in another set;
//! - body 8: a load of line 17 of the step before, whose block the touch
//!   of the pass before put in the data ERAT.
//!
//! The capture runs each body in four rounds, two of 4096 passes a run
//! and two of 1024.

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_long_for, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, MULLD, P};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_touch_block_load";

/// The bodies the capture times in each round.
const BODIES: usize = 9;

/// The rounds the capture runs each body in.
const ROUNDS: usize = 4;

/// The loops the capture times.
const LOOPS: usize = ROUNDS * BODIES;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_424c;

/// log2 of each loop's iterations on the console in rounds 0 and 1, and
/// in rounds 2 and 3.
const LONG_LOG2: u32 = 12;
const SHORT_LOG2: u32 = 10;

/// `add r26, r28, r27`, `addi r27, r27, 8192`,
/// `rlwinm r27, r27, 0, 9, 31`: the pass's 8 KB step of the ring.
const STEP: [u32; 3] = [0x7f5c_da14, 0x3b7b_2000, 0x577b_027e];
/// `dcbt r26, r16`, with r16 = 0.
const DCBT: u32 = 0x7c1a_822c;
/// `dcbz r26, r16`.
const DCBZ: u32 = 0x7c1a_87ec;
/// `ldx r11, r12, r14`, `add r12, r10, r11`, `addi r14, r14, 8192`,
/// `rlwinm r14, r14, 0, 15, 31`: the next L2 line of the ring in set 41.
const LQ: [u32; 4] = [0x7d6c_702a, 0x7d8a_5a14, 0x39ce_2000, 0x55ce_03fe];
/// `ld r11, 2176(r26)`, `add r12, r10, r11`: line 17 of the step's block.
const LM: [u32; 2] = [0xe97a_0880, 0x7d8a_5a14];
/// `ld r11, -6016(r26)`, `add r12, r10, r11`: line 17 of the step
/// before.
const LX: [u32; 2] = [0xe97a_e880, 0x7d8a_5a14];
/// `ori 0, 0, 0`.
const NOP: u32 = 0x6000_0000;

/// Where the replay places the probe's two buffers.
const A: u64 = 0x80_0000;
const B: u64 = 0x100_0000;
/// The bytes of the probe's buffer B.
const B_BYTES: u64 = 8 * 1024 * 1024 + 64 * 1024;

const SEEDS: &[Seed] = &[
    Seed::Gpr(10, A + 640),
    Seed::Gpr(12, A + 640),
    Seed::Gpr(14, 4608),
    Seed::Gpr(15, 1),
    Seed::Gpr(16, 0),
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
    assert_eq!(p.len(), 8 * (2 * LOOPS + 5));
    let words: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    assert_eq!(words[2 * LOOPS + 4], DONE, "the probe wrote every word");
    assert_eq!(
        &words[2 * LOOPS + 1..2 * LOOPS + 4],
        [15, u64::from(LONG_LOG2), u64::from(SHORT_LOG2)]
    );
    assert_eq!(words[2 * LOOPS], 0, "every buffer is 64 KB aligned");
    words
}

/// Body `b`'s fastest run in each round, in core cycles an iteration.
fn console_cycles(words: &[u64], b: usize) -> [f64; ROUNDS] {
    std::array::from_fn(|r| {
        let log2 = if r < 2 { LONG_LOG2 } else { SHORT_LOG2 };
        (words[2 * (BODIES * r + b)] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << log2) as f64
    })
}

/// Body `b`, in the probe's order.
fn body(b: usize) -> Vec<u32> {
    let first = match b {
        1 | 3 | 7 | 8 => DCBT,
        4 | 5 => DCBZ,
        _ => NOP,
    };
    let load: &[u32] = match b {
        2..=4 => &LM,
        6 | 7 => &LQ,
        8 => &LX,
        _ => &[],
    };
    [&P[..], &STEP, &[first], &[NOP; 7], load, &[MULLD; 80]].concat()
}

/// The passes a replay runs before it times any. The ring of 16 L2
/// lines is in the L2 after 16 passes.
const WARM: u64 = 32;

/// The passes a replay times.
const TIMED: u64 = 32;

/// CellGov's cycles an iteration for body `b`.
fn cellgov_cycles(b: usize) -> f64 {
    let r = Replay {
        loop_index: b,
        words: looped(&body(b)),
        seeds: SEEDS,
    };
    replay_long_for(&r, WARM, TIMED).expect("the loop replays")
}

/// The bodies whose replay lies outside the console's window, with the
/// signed gap the model stays inside, in cycles an iteration. Each gap
/// is open work:
/// - 0, 1, 5, 6 and 7: a pass with no load from memory takes the console
///   6 to 7 cycles more than CellGov, with a `nop`, a touch or a `dcbz`.
/// - 3 and 8: a load from memory whose block the data ERAT holds costs
///   the console 409 to 411 cycles, and CellGov 418.
const RESIDUALS: [(usize, f64); 7] = [
    (0, -7.5),
    (1, -6.5),
    (3, 3.0),
    (5, -6.5),
    (6, -6.5),
    (7, -6.5),
    (8, 3.0),
];

/// Each body's spread row: CellGov's cycles, the console's fastest run
/// over the four rounds, and the gap to the slowest round's fastest run.
fn rows() -> Vec<SpreadRow> {
    let w = console_words();
    (0..BODIES)
        .map(|b| {
            let rounds = console_cycles(&w, b);
            let fastest = rounds.into_iter().fold(f64::INFINITY, f64::min);
            let slowest = rounds.into_iter().fold(0.0, f64::max);
            (
                b,
                cellgov_cycles(b),
                fastest,
                slowest - fastest,
                tick_per((1u64 << SHORT_LOG2) as f64),
            )
        })
        .collect()
}

#[test]
fn a_load_from_memory_after_an_access_to_its_block_replays_within_the_console_s_window_or_on_the_side_its_named_residual_gives(
) {
    assert_within_spread_or_residual(&rows(), &RESIDUALS);
}
