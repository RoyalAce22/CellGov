//! Checks the `ppu_issue_touch_hit_distance` console capture for the cost
//! of an L1 hit after a touch in the same set. The two rounds run the
//! bodies in opposite orders.

use crate::console_ppu_issue_timing::{replay, Replay};
use crate::console_ppu_issue_touch_reload::{assert_within, IN_ORDER_CHASE_GAP};
use crate::console_ppu_issue_touch_set_hit_wait::{looped, M, MULLD, P, SEEDS, TL, TN, TS};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

const PROBE: &str = "ppu_issue_touch_hit_distance";

const BODIES: usize = 12;

const LOOPS: usize = 2 * BODIES;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_4844;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

const NOP: u32 = 0x6000_0000;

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

/// Returns the fastest console measurement for body `b` across both rounds, in core cycles per iteration.
fn console_cycles(words: &[u64], b: usize) -> f64 {
    let fastest = words[2 * b].min(words[2 * (BODIES + b)]);
    (fastest * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// Builds loop bodies in console payload order.
fn body(b: usize) -> Vec<u32> {
    let w = [MULLD; 40];
    let tln = [NOP, TL[1], TL[2]];
    let touch: &[u32] = match b {
        0..=9 => [&TN, &TS][b % 2],
        10 => &tln,
        11 => &TL,
        _ => panic!("body {b} is not in the capture"),
    };
    let between: &[u32] = match b / 2 {
        1 => &[NOP],
        2 => &[NOP, NOP],
        3 => &[M],
        _ => &[],
    };
    let two_hits = [P, P].concat();
    let hits: &[u32] = if b / 2 == 4 { &two_hits } else { &P };
    [&P[..], touch, between, hits, &w].concat()
}

fn cellgov_cycles(b: usize) -> f64 {
    let r = Replay {
        loop_index: b,
        words: looped(&body(b)),
        seeds: SEEDS,
    };
    replay(&r, 0).expect("the loop replays")
}

/// Pairs each body with a touch and its `nop` control.
const PAIRS: [(usize, usize); 6] = [(0, 1), (2, 3), (4, 5), (6, 7), (8, 9), (10, 11)];

/// Allowed difference in the cost of a touch, in cycles.
const TOUCH_GAP: f64 = 2.0;

#[test]
fn a_touch_adds_as_much_to_a_hit_in_its_set_at_every_distance_and_to_a_second_hit() {
    let w = console_words();
    for (none, touch) in PAIRS {
        let cellgov = cellgov_cycles(touch) - cellgov_cycles(none);
        let console = console_cycles(&w, touch) - console_cycles(&w, none);
        assert!(
            (console - cellgov).abs() <= TOUCH_GAP,
            "body {touch}: the touch adds {cellgov:.2} cycles to CellGov's pass and \
             {console:.2} to the console's, more than {TOUCH_GAP} apart",
        );
    }
}

#[test]
fn a_hit_at_every_distance_from_a_touch_of_its_set_replays_within_the_chase_spread() {
    let w = console_words();
    for b in 0..BODIES {
        assert_within(
            b,
            cellgov_cycles(b),
            console_cycles(&w, b),
            IN_ORDER_CHASE_GAP,
        );
    }
}
