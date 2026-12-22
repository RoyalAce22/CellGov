//! Checks the `ppu_issue_touch_block_load` console capture for loads after
//! `nop`, `dcbt` or `dcbz` in a ring of memory blocks. Body 8 loads from
//! the preceding block, whose translation the previous touch put in the
//! data ERAT.

use crate::console_ppu_issue_timing::{
    agreeing, assert_within_spread_or_residual, replay_long_for, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, MULLD, P};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

const PROBE: &str = "ppu_issue_touch_block_load";

const BODIES: usize = 9;

/// The rounds the capture runs each body in.
const ROUNDS: usize = 4;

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
const DCBT: u32 = 0x7c1a_822c;
const DCBZ: u32 = 0x7c1a_87ec;
/// `ldx r11, r12, r14`, `add r12, r10, r11`, `addi r14, r14, 8192`,
/// `rlwinm r14, r14, 0, 15, 31`: the next L2 line of the ring in set 41.
const LQ: [u32; 4] = [0x7d6c_702a, 0x7d8a_5a14, 0x39ce_2000, 0x55ce_03fe];
/// `ld r11, 2176(r26)`, `add r12, r10, r11`: line 17 of the step's block.
const LM: [u32; 2] = [0xe97a_0880, 0x7d8a_5a14];
/// `ld r11, -6016(r26)`, `add r12, r10, r11`: line 17 of the step
/// before.
const LX: [u32; 2] = [0xe97a_e880, 0x7d8a_5a14];
const NOP: u32 = 0x6000_0000;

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
        [15, u64::from(LONG_LOG2), u64::from(SHORT_LOG2)]
    );
    assert_eq!(words[2 * LOOPS], 0, "every buffer is 64 KB aligned");
    words
}

/// Fastest console run per round, in core cycles per iteration.
fn console_cycles(words: &[u64], b: usize) -> [f64; ROUNDS] {
    std::array::from_fn(|r| {
        let log2 = if r < 2 { LONG_LOG2 } else { SHORT_LOG2 };
        (words[2 * (BODIES * r + b)] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << log2) as f64
    })
}

/// Bodies in console payload order.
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

/// Warmup passes. The 16-line ring reaches L2 after 16 passes.
const WARM: u64 = 32;

const TIMED: u64 = 32;

fn cellgov_cycles(b: usize) -> f64 {
    let r = Replay {
        loop_index: b,
        words: looped(&body(b)),
        seeds: SEEDS,
    };
    replay_long_for(&r, WARM, TIMED).expect("the loop replays")
}

/// Signed residual bounds in cycles per iteration.
///
/// - Bodies 0, 1, 5, 6 and 7: CellGov is 6 to 7 cycles faster without
///   a load from memory.
/// - Bodies 3, 4 and 8: a load from memory with a translation in the data
///   ERAT costs 408 to 411 cycles on the console and 418 in CellGov.
const RESIDUALS: [(usize, f64); 8] = [
    (0, -7.5),
    (1, -6.5),
    (3, 3.0),
    (4, 3.5),
    (5, -6.5),
    (6, -6.5),
    (7, -6.5),
    (8, 3.0),
];

/// Spread rows use the fastest round and the spread from [`agreeing`].
/// For body 4, the outlier takes 1635 cycles. The other rounds take
/// 1585 to 1586 cycles.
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
