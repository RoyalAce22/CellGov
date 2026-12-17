//! CellGov's PPU timing against the `ppu_issue_load_set_reload` console
//! capture. Each body loads an L1-held line H, loads a memory line in L1
//! set 0, and then:
//!
//! - bodies 0 and 1: 0 or 128 independent `addi`, then a load of an L2
//!   line in set 0;
//! - body 2: no second load;
//! - bodies 3 and 4: 0 or 128 `addi`, then a load of an L2 line in
//!   another set.
//!
//! The capture runs each body in two rounds in opposite orders.

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_long_for, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, MULLD, P};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_load_set_reload";

/// The bodies the capture times in each round.
const BODIES: usize = 5;

/// The loops the capture times: each body in 2 rounds.
const LOOPS: usize = 2 * BODIES;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_4c57;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `add r26, r28, r27`, `addi r27, r27, 8192`,
/// `rlwinm r27, r27, 0, 9, 31`: the pass's 8 KB step of the ring.
const STEP: [u32; 3] = [0x7f5c_da14, 0x3b7b_2000, 0x577b_027e];
/// `ld r11, 0(r26)`, `add r12, r10, r11`: the memory line in set 0.
const LO: [u32; 2] = [0xe97a_0000, 0x7d8a_5a14];
/// `ldx r11, r12, r14`, `add r12, r10, r11`, `addi r14, r14, 8192`,
/// `rlwinm r14, r14, 0, 15, 31`: the next L2 line of the ring in set 41.
const LQ: [u32; 4] = [0x7d6c_702a, 0x7d8a_5a14, 0x39ce_2000, 0x55ce_03fe];
/// `ld r11, -32768(r26)`, `add r12, r10, r11`: the line the memory load
/// brought four passes back, in set 0.
const LR: [u32; 2] = [0xe97a_8000, 0x7d8a_5a14];
/// `addi r9, r8, 1`.
const INDEPENDENT: u32 = 0x3928_0001;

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

/// Body `b`'s fastest run in each round, faster first, in core cycles per
/// iteration.
fn console_cycles(words: &[u64], b: usize) -> (f64, f64) {
    let per =
        |ticks: u64| (ticks * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64;
    let (r0, r1) = (per(words[2 * b]), per(words[2 * (BODIES + b)]));
    (r0.min(r1), r0.max(r1))
}

/// Body `b`, in the probe's order.
fn body(b: usize) -> Vec<u32> {
    let distance = if b == 1 || b == 4 { 128 } else { 0 };
    let load: &[u32] = match b {
        0 | 1 => &LR,
        2 => &[],
        3 | 4 => &LQ,
        _ => panic!("body {b} is not in the capture"),
    };
    [
        &P[..],
        &STEP,
        &LO,
        &vec![INDEPENDENT; distance],
        load,
        &[MULLD; 80],
    ]
    .concat()
}

/// CellGov's cycles per iteration for body `b`.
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
/// signed gap the model stays inside, in cycles per iteration. Each gap
/// is a difference that the model does not yet close:
/// - 0: a load of an L2 line in the memory load's set takes 19 cycles
///   longer than one in another set on the console. CellGov's takes 14
///   cycles under the console's, and 7 under its own load in another
///   set. The load does not return early, as one after a memory touch
///   does.
/// - 2: the memory load alone costs 15 cycles more in CellGov.
/// - 3 and 4: a load of an L2 line in another set, 6 and 14 cycles over.
const RESIDUALS: [(usize, f64); 4] = [(0, -14.5), (2, 16.0), (3, 6.5), (4, 14.5)];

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
fn a_load_of_an_l2_line_after_a_load_from_memory_in_its_set_replays_within_the_console_s_window_or_on_the_side_its_named_residual_gives(
) {
    assert_within_spread_or_residual(&rows(), &RESIDUALS);
}
