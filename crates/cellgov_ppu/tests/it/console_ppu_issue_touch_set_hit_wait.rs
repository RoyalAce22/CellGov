//! CellGov's PPU timing against the `ppu_issue_touch_set_hit_wait`
//! console capture. Each loop loads an L1-held line H, then:
//!
//! - loops 0 to 11: no touch or a touch of a memory line in H's set,
//!   then 0, 1, 2, 4, 8 or 16 `mulld` off the chain, then a load of H;
//! - loop 12: a touch of an L2 line in H's set, then a load of H;
//! - loops 13 and 14: a touch of a memory line in H's set or none, then
//!   two loads of H.

use crate::console_ppu_issue_timing::{replay, Replay, Seed};
use crate::console_ppu_issue_touch_reload::{assert_within, IN_ORDER_CHASE_GAP};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_touch_set_hit_wait";

/// The loops the capture times.
const LOOPS: usize = 15;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_5357;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `ld r11, 4096(r12)`, `add r12, r10, r11`: the L1-held line H.
const P: [u32; 2] = [0xe96c_1000, 0x7d8a_5a14];
/// `dcbt r24, r25`, `addis r25, r25, 1`, `rlwinm r25, r25, 0, 9, 31`:
/// a memory line in H's L1 set.
const TS: [u32; 3] = [0x7c18_ca2c, 0x3f39_0001, 0x5739_027e];
/// [`TS`] with `ori 0, 0, 0` for the touch.
const TN: [u32; 3] = [0x6000_0000, 0x3f39_0001, 0x5739_027e];
/// `dcbt r26, r29`, `addi r29, r29, 8192`, `rlwinm r29, r29, 0, 14, 31`:
/// an L2-held line in H's L1 set.
const TL: [u32; 3] = [0x7c1a_ea2c, 0x3bbd_2000, 0x57bd_03be];
/// `mulld r9, r9, r15`: off the chain.
const M: u32 = 0x7d29_79d2;
/// `mulld r12, r12, r15`, with r15 = 1.
const MULLD: u32 = 0x7d8c_79d2;

/// Where the replay places the probe's two buffers.
const A: u64 = 0x80_0000;
const S: u64 = 0x100_0000;

const SEEDS: &[Seed] = &[
    Seed::Gpr(9, 1),
    Seed::Gpr(10, A + 640),
    Seed::Gpr(12, A + 640),
    Seed::Gpr(15, 1),
    Seed::Gpr(24, S + 32 * 1024 + 37 * 128),
    Seed::Gpr(25, 0),
    Seed::Gpr(26, A + 256 * 1024 + 4736),
    Seed::Gpr(29, 0),
    // Sizes the replay's memory past the buffer of set-37 lines.
    Seed::Ring(30, S, 0x90_0000, false),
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
        (5, u64::from(ITERATIONS_LOG2))
    );
    assert_eq!(words[2 * LOOPS], 0, "every buffer is 64 KB aligned");
    words
}

/// Loop `k`'s fastest run, in core cycles an iteration.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// `body` closed by its `bdnz`.
fn looped(body: &[u32]) -> &'static [u32] {
    let mut words = body.to_vec();
    words.push(0x4200_0000 | ((4 * body.len() as u32).wrapping_neg() & 0xfffc));
    Box::leak(words.into_boxed_slice())
}

/// Loop `k`'s body, in the probe's order.
fn body(k: usize) -> Vec<u32> {
    let w = vec![MULLD; 40];
    match k {
        0 | 1 => [&P[..], [&TN, &TS][k], &P, &w].concat(),
        2..=11 => {
            let m = vec![M; [1, 2, 4, 8, 16][(k - 2) / 2]];
            [&P[..], [&TN, &TS][k % 2], &m, &P, &w].concat()
        }
        12 => [&P[..], &TL, &P, &w].concat(),
        _ => [&P[..], [&TS, &TN][k - 13], &P, &P, &w].concat(),
    }
}

/// CellGov's cycles an iteration for loop `k`.
fn cellgov_cycles(k: usize) -> f64 {
    let r = Replay {
        loop_index: k,
        words: looped(&body(k)),
        seeds: SEEDS,
    };
    replay(&r, 0).expect("the loop replays")
}

/// The loops with a touch of a memory line in H's set and then 0, 1, 2,
/// 4, 8 or 16 multiplies before the hit, each beside its loop with no
/// touch.
const DISTANCES: [(usize, usize); 6] = [(0, 1), (2, 3), (4, 5), (6, 7), (8, 9), (10, 11)];

/// The most cycles by which the wait that the touch adds to CellGov's
/// pass may differ from the console's.
const WAIT_GAP: f64 = 12.0;

/// The touch loop whose wait lies outside [`WAIT_GAP`], and the most
/// cycles that CellGov's wait may lie below the console's. The console's
/// touch adds 43 cycles at distance 0, and 28 to 34 at the five other
/// distances. In the `ppu_issue_touch_page` and `ppu_issue_victim_choice`
/// captures, a touch in a new 4 KB block adds 30 to 32.
const WAIT_RESIDUAL: (usize, f64) = (1, 13.0);

#[test]
fn a_hit_after_a_memory_touch_of_its_set_waits_as_long_at_every_distance_up_to_sixteen_multiplies()
{
    let w = console_words();
    for (none, touch) in DISTANCES {
        let cellgov = cellgov_cycles(touch) - cellgov_cycles(none);
        let console = console_cycles(&w, touch) - console_cycles(&w, none);
        if touch == WAIT_RESIDUAL.0 {
            let below = console - cellgov;
            assert!(
                below > WAIT_GAP && below <= WAIT_RESIDUAL.1,
                "loop {touch}: the touch adds {cellgov:.2} cycles to CellGov's pass and \
                 {console:.2} to the console's; the residual holds a gap below it from \
                 {WAIT_GAP} to {}",
                WAIT_RESIDUAL.1,
            );
            continue;
        }
        assert!(
            (console - cellgov).abs() <= WAIT_GAP,
            "loop {touch}: the touch adds {cellgov:.2} cycles to CellGov's pass and \
             {console:.2} to the console's, more than {WAIT_GAP} apart",
        );
    }
}

#[test]
fn a_hit_after_a_touch_of_its_set_replays_within_the_chase_spread() {
    let w = console_words();
    for k in 0..LOOPS {
        assert_within(
            k,
            cellgov_cycles(k),
            console_cycles(&w, k),
            IN_ORDER_CHASE_GAP,
        );
    }
}
