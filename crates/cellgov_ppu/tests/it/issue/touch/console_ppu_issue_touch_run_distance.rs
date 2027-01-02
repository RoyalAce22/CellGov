//! CellGov's PPU timing against the `ppu_issue_touch_run_distance` console capture.
//!
//! Each load feeds the remaining multiply chain. The capture runs each
//! body in two rounds in opposite orders.

use crate::console_ppu_issue_timing::{
    assert_within_spread_or_residual, replay_long_for, tick_per, Replay, Seed, SpreadRow,
};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, MULLD};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

const PROBE: &str = "ppu_issue_touch_run_distance";

const BODIES: usize = 16;

/// The loops the capture times: each body in 2 rounds.
const LOOPS: usize = 2 * BODIES;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5054_5244;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 10;

/// `add r26, r28, r27`, `addi r27, r27, 16384`,
/// `rlwinm r27, r27, 0, 9, 31`: the pass's 16 KB step of the ring.
const STEP: [u32; 3] = [0x7f5c_da14, 0x3b7b_4000, 0x577b_027e];
/// `dcbt 0, r26`, `addi r26, r26, 128`: a touch of the next line.
const TOUCH: [u32; 2] = [0x7c00_d22c, 0x3b5a_0080];
/// `ld r11, 0(r29)`, `add r12, r10, r11`: a load of the line the L1
/// holds, and its use.
const HOT: [u32; 2] = [0xe97d_0000, 0x7d8a_5a14];
/// `ori r0, r0, 0`.
const NOP: u32 = 0x6000_0000;
/// The `mulld` of the chain that follows the touches.
const CHAIN: usize = 800;
/// The no-ops of bodies 14 and 15.
const NOPS: usize = 2000;

/// Where the replay places the probe's buffer.
const B: u64 = 0x100_0000;
/// The bytes of the probe's buffer.
const B_BYTES: u64 = 8 * 1024 * 1024 + 64 * 1024;
/// Where the replay places the line the L1 holds.
const H: u64 = 0x80_0000;

const SEEDS: &[Seed] = &[
    Seed::Gpr(10, 1),
    Seed::Gpr(12, 1),
    Seed::Gpr(15, 1),
    Seed::Gpr(27, 0),
    Seed::Gpr(28, B),
    Seed::Gpr(29, H),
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
    let run = |n: usize| TOUCH.repeat(n);
    // A run of `n` touches, then the load after `d` of the chain's `mulld`.
    let load_after = |n: usize, d: usize| {
        [run(n), vec![MULLD; d], HOT.to_vec(), vec![MULLD; CHAIN - d]].concat()
    };
    let pass: Vec<u32> = match b {
        0..=2 => [run([0, 32, 128][b]), vec![MULLD; CHAIN]].concat(),
        3..=9 => load_after(128, [0, 25, 50, 100, 200, 400, 800][b - 3]),
        10..=13 => load_after(32, [0, 50, 200, 800][b - 10]),
        14 => [vec![NOP; NOPS], vec![MULLD; CHAIN]].concat(),
        15 => [run(128), vec![NOP; NOPS], HOT.to_vec(), vec![MULLD; CHAIN]].concat(),
        _ => panic!("body {b} is not in the capture"),
    };
    [&STEP[..], &pass].concat()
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

const WARM: u64 = 2;

const TIMED: u64 = 4;

/// Signed error bounds outside the console's spread, in cycles per iteration.
/// The console's 2000 no-ops take about 4090 cycles. CellGov takes about 2000.
const RESIDUALS: [(usize, f64); 16] = [
    (0, -60.5),
    (1, -133.5),
    (2, 221.5),
    (3, -483.5),
    (4, -494.0),
    (5, -426.5),
    (6, -224.5),
    (7, -207.0),
    (8, -395.0),
    (9, -456.0),
    (10, 161.5),
    (11, 247.0),
    (12, 187.5),
    (13, 295.5),
    (14, -2150.0),
    (15, -2492.0),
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
fn a_load_after_a_touch_run_replays_within_the_console_s_window_or_on_the_side_its_named_residual_gives(
) {
    assert_within_spread_or_residual(&rows(), &RESIDUALS);
}

/// The no-load body each load body is measured from.
fn base(b: usize) -> usize {
    match b {
        3..=9 => 2,
        10..=13 => 1,
        _ => panic!("body {b} has no load after a touch run"),
    }
}

/// Signed error bounds for the cost of a load, in cycles per iteration.
/// After 128 touches, requests are 70 cycles apart in CellGov. The console
/// takes about 76 cycles between requests after the sixth touch.
const DISTANCE_RESIDUALS: [(usize, f64); 11] = [
    (3, -645.5),
    (4, -656.0),
    (5, -588.5),
    (6, -386.5),
    (7, -369.0),
    (8, -557.0),
    (9, -618.0),
    (10, 389.5),
    (11, 475.0),
    (12, 415.5),
    (13, 523.5),
];

/// Load cost relative to the matching body with no load, in core cycles.
/// The smallest and largest console costs pair the fastest round of one
/// body with the slowest round of the other.
fn distance_rows() -> Vec<SpreadRow> {
    let w = console_words();
    (3..=13)
        .map(|b| {
            let (fast, slow) = console_cycles(&w, b);
            let (base_fast, base_slow) = console_cycles(&w, base(b));
            let least = fast - base_slow;
            (
                b,
                cellgov_cycles(b) - cellgov_cycles(base(b)),
                least,
                (slow - base_fast) - least,
                tick_per((1u64 << ITERATIONS_LOG2) as f64),
            )
        })
        .collect()
}

#[test]
fn a_load_after_a_touch_run_adds_its_console_cost_at_each_distance_or_its_named_residual() {
    assert_within_spread_or_residual(&distance_rows(), &DISTANCE_RESIDUALS);
}
