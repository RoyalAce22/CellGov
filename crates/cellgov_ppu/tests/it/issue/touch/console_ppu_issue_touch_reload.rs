//! CellGov's PPU timing against the `ppu_issue_touch_reload` console capture.
//!
//! The second touch in loop 2 finds the line in flight in CellGov.
//! The `ppu_issue_touch_hit_count` capture shows that L1 hits do not count
//! toward the touches that release the load.
//!
//! On the console, loop 2 costs as much as loop 0. CellGov retains four of
//! the eight lines from the preceding pass, so the load still waits.

use crate::console_ppu_issue_timing::{replay, Replay, Seed};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

const PROBE: &str = "ppu_issue_touch_reload";

/// The payload's word 11 when the probe wrote every word.
const DONE: u64 = 0x5050_5452;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `ld r4, 0(r4)`.
const LD: u32 = 0xe884_0000;
/// `dcbt 0, r4`: the line the next load reads.
const DCBT_R4: u32 = 0x7c00_222c;
/// `rlwinm r10, r4, 0, 19, 24`: the L1 set bits of r4's line.
const SET_BITS: u32 = 0x548a_04f0;
/// `add r10, r10, r20`: the line of r20's buffer in the same L1 set.
const IN_BUFFER: u32 = 0x7d4a_a214;
/// `dcbt 0, r10`.
const DCBT_R10: u32 = 0x7c00_522c;
/// `addi r10, r10, 8192`: the next line in the same L1 set.
const NEXT_IN_SET: u32 = 0x394a_2000;
/// `ori 0, 0, 0`.
const NOP: u32 = 0x6000_0000;

/// Where the replay places the 8 MB ring and the conflict buffer.
const MEM_RING: u64 = 0x100_0000;
const CONFLICT: u64 = 0x80_0000;

const SEEDS: &[Seed] = &[
    Seed::Ring(4, MEM_RING, 8 * 1024 * 1024, false),
    Seed::Gpr(20, CONFLICT),
];

pub(crate) fn console_words() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 96);
    let words: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(words[11], DONE, "the probe wrote every word");
    assert_eq!((words[9], words[10]), (5, u64::from(ITERATIONS_LOG2)));
    words
}

/// Loop `k`'s fastest run, in core cycles a load.
pub(crate) fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

fn looped(body: &[u32]) -> &'static [u32] {
    let mut words = body.to_vec();
    words.push(0x4200_0000 | ((4 * body.len() as u32).wrapping_neg() & 0xfffc));
    Box::leak(words.into_boxed_slice())
}

/// The eight touches of other lines in the L1 set of r4's line.
fn conflicts() -> Vec<u32> {
    let mut w = vec![SET_BITS, IN_BUFFER];
    for _ in 0..8 {
        w.extend([DCBT_R10, NEXT_IN_SET]);
    }
    w
}

fn body(k: usize) -> Vec<u32> {
    let c = conflicts();
    match k {
        0 => vec![DCBT_R4, LD],
        1 => [&[DCBT_R4][..], &c, &[NOP, LD]].concat(),
        2 => [&[DCBT_R4][..], &c, &[DCBT_R4, LD]].concat(),
        _ => [&c[..], &[LD]].concat(),
    }
}

/// CellGov's cycles a load for loop `k`.
pub(crate) fn cellgov_cycles(k: usize) -> f64 {
    let r = Replay {
        loop_index: k,
        words: looped(&body(k)),
        seeds: SEEDS,
    };
    replay(&r, 0).expect("the loop replays")
}

/// The gap of the touch loop alone, a chase in line order through memory.
pub(crate) const IN_ORDER_CHASE_GAP: f64 = 0.10;

pub(crate) fn assert_within(k: usize, cellgov: f64, console: f64, gap: f64) {
    assert!(
        (console - cellgov).abs() / console <= gap,
        "loop {k}: CellGov {cellgov:.2} cycles a load, the console's fastest {console:.2}, \
         more than {gap} of it apart",
    );
}

/// Relative tolerance for loop 0, the touch followed by the load.
/// The console takes 420.2 cycles per load. The model's
/// [memory load-use latency](cellgov_ps3_abi::hw::ppu_issue::PPU_MEMORY_LOAD_USE_CYCLES)
/// is 5.7% higher.
const TOUCH_THEN_LOAD_GAP: f64 = 0.01;

#[test]
fn a_touched_load_replays_within_one_percent_alone_and_within_the_chase_spread_after_eight_touches_in_its_set(
) {
    let w = console_words();
    for (k, gap) in [(0, TOUCH_THEN_LOAD_GAP), (1, IN_ORDER_CHASE_GAP)] {
        assert_within(k, cellgov_cycles(k), console_cycles(&w, k), gap);
    }
}

#[test]
fn a_second_touch_after_eight_touches_in_its_l1_set_brings_the_line_no_earlier_than_the_first() {
    let w = console_words();
    let (touch, retouch) = (cellgov_cycles(0), cellgov_cycles(2));
    let (console_touch, console_retouch) = (console_cycles(&w, 0), console_cycles(&w, 2));
    for (who, retouch, touch) in [
        ("CellGov", retouch, touch),
        ("console", console_retouch, console_touch),
    ] {
        assert!(
            retouch >= touch,
            "{who}: a load after a second touch takes {retouch:.2} cycles, \
             less than after the first touch alone ({touch:.2})",
        );
    }
}
