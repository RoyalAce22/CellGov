//! CellGov's PPU timing against the `ppu_issue_victim_hit` console
//! capture. Each loop of loops 0 to 17 loads four lines B0 to B3 of one
//! L1 set in order, so B0 becomes the set's next victim, and then runs a
//! dependent multiply chain:
//!
//! - loops 0 to 8: no touch, with nops before or after the multiplies;
//! - loops 9 to 17: a touch of a fifth line of the set in memory, whose
//!   reload evicts B0, then a load of B0, B1 or B3 before the reload
//!   returns, or none.
//!
//! Loops 18 to 26 time the parts of a load-and-add link on L1 hits, and
//! loops 27 to 30 time chains through the set's lines. Loops 31 to 38
//! repeat loops 5, 9 to 14 and 0 on four lines of another buffer, R0 to
//! R3, and loops 39 to 42 hit the line a pass loaded last, right after a
//! touch.
//!
//! The test asserts the loops of L1 hits with no touch that `NO_TOUCH`
//! lists. In this capture, a hit on B0 before the touch's reload returns
//! adds no cycles (loop 10 against loop 9), and a hit on R0 adds 196
//! (loop 33 against 32). The `ppu_issue_victim_layout` capture repeats
//! both layouts in two rounds, and there the hit adds none in each.
//!
//! The console's link of a load and an `add` takes 7 cycles: 2 from the
//! load to the `add`, and 5 from the `add` to the next load's address
//! (loops 18, 20 and 26). CellGov's takes 7 too. Two nops between the
//! load and the `add` add 1 cycle a link on the console (loop 23) and
//! none in CellGov, so the test leaves loop 23 out.

use crate::console_ppu_issue_timing::{replay, Replay, Seed};
use crate::console_ppu_issue_touch_reload::{assert_within, IN_ORDER_CHASE_GAP};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_victim_hit";

/// The loops the capture times.
const LOOPS: usize = 43;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_5648;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `ld r11, k(r12)`: B0 to B7, 8 KB apart in one L1 set.
const LD_B: [u32; 8] = [
    0xe96c_0000,
    0xe96c_2000,
    0xe96c_4000,
    0xe96c_6000,
    0xe96c_8000,
    0xe96c_a000,
    0xe96c_c000,
    0xe96c_e000,
];
/// `add r12, r10, r11`: B0 again, after the load returns.
const ADD_B0: u32 = 0x7d8a_5a14;
/// `dcbt r24, r25`: a memory line of the set.
const DCBT_B4: u32 = 0x7c18_ca2c;
/// `addis r25, r25, 1`.
const NEXT_B4: u32 = 0x3f39_0001;
/// `clrlwi r25, r25, 9`.
const WRAP_B4: u32 = 0x5739_027e;
/// `ld r9, 0(r10)`: B0, off the chain.
const LD_B0_OFF_CHAIN: u32 = 0xe92a_0000;
/// `mulld r12, r12, r15`, with r15 = 1.
const MULLD: u32 = 0x7d8c_79d2;
/// `ori 0, 0, 0`.
const NOP: u32 = 0x6000_0000;
/// `add r11, r11, r14`, with r14 = 0.
const ADD_R11: u32 = 0x7d6b_7214;
/// `add r12, r12, r14`.
const ADD_R12: u32 = 0x7d8c_7214;
/// `mulld r11, r11, r15`.
const MULLD_R11: u32 = 0x7d6b_79d2;

/// Where the replay places the probe's two buffers.
const CONFLICT: u64 = 0x80_0000;
const FAR: u64 = 0x100_0000;
/// The offset of the L1 set, 37, in a line address.
const SET_OFF: u64 = 37 * 128;
/// B0's address.
const B0: u64 = CONFLICT + 0x8000 + SET_OFF;

const SEEDS: &[Seed] = &[
    Seed::Gpr(10, B0),
    Seed::Gpr(12, B0),
    Seed::Gpr(14, 0),
    Seed::Gpr(15, 1),
    Seed::Gpr(24, FAR + 0x8000 + SET_OFF),
    Seed::Gpr(25, 0),
    // Sizes the replay's memory past the buffer of B4 lines.
    Seed::Ring(30, FAR + 0x90_0000, 0x10_0000, false),
];

/// Where the replay places the 32 KB buffer of R lines.
const R_BUF: u64 = 0x60_0000;
/// R0's address.
const R0: u64 = R_BUF + SET_OFF;

/// [`SEEDS`] with the chain on the R lines.
const SEEDS_R: &[Seed] = &[
    Seed::Gpr(10, R0),
    Seed::Gpr(12, R0),
    Seed::Gpr(14, 0),
    Seed::Gpr(15, 1),
    Seed::Gpr(24, FAR + 0x8000 + SET_OFF),
    Seed::Gpr(25, 0),
    Seed::Ring(30, FAR + 0x90_0000, 0x10_0000, false),
];

/// Whether loop `k` runs on the R lines.
fn on_r(k: usize) -> bool {
    (31..=38).contains(&k) || k == 41 || k == 42
}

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

/// The load of line `i` on the chain.
fn ld(i: usize) -> [u32; 2] {
    [LD_B[i], ADD_B0]
}

/// `body` `n` times.
fn times(body: &[u32], n: usize) -> Vec<u32> {
    body.repeat(n)
}

/// Loop `k`'s body, in the probe's order.
fn body(k: usize) -> Vec<u32> {
    let chain: Vec<u32> = (0..4).flat_map(ld).collect();
    let touch = [DCBT_B4, NEXT_B4, WRAP_B4];
    let nops = |n: usize| vec![NOP; n];
    let wait = |n: usize| vec![MULLD; n];
    let after_touch =
        |before: &[u32], after: &[u32]| [&chain[..], &touch, before, &wait(56), after].concat();
    match k {
        0..=5 => [&chain[..], &nops(k), &wait(56), &ld(0)].concat(),
        6 => [&chain[..], &wait(57), &ld(0)].concat(),
        7 => [&chain[..], &nops(5), &wait(57), &ld(0)].concat(),
        8 => [&chain[..], &wait(56), &ld(0), &nops(5)].concat(),
        9 => after_touch(&nops(2), &ld(0)),
        10 => after_touch(&ld(0), &ld(0)),
        11 => after_touch(&ld(1), &ld(0)),
        12 => after_touch(&ld(3), &ld(0)),
        13 => after_touch(&ld(0), &nops(2)),
        14 => after_touch(&nops(2), &nops(2)),
        15 => after_touch(&[LD_B0_OFF_CHAIN, NOP], &ld(0)),
        16 => after_touch(&[ld(0), ld(0)].concat(), &ld(0)),
        17 => after_touch(&nops(3), &ld(0)),
        18 => times(&ld(0), 8),
        20 => times(&[LD_B[0], ADD_R11, ADD_B0], 8),
        21 => times(&[LD_B[0], NOP, ADD_B0], 8),
        22 => times(&[LD_B[0], ADD_B0, NOP], 8),
        23 => times(&[LD_B[0], NOP, NOP, ADD_B0], 8),
        24 => times(&[LD_B[0], ADD_B0, NOP, NOP], 8),
        25 => times(&[ADD_R12], 8),
        26 => times(&[LD_B[0], MULLD_R11, ADD_B0], 4),
        27 => (0..8).flat_map(ld).collect(),
        29 => (0..8)
            .flat_map(|i| [&[LD_B[i]][..], &nops(4), &[ADD_B0]].concat())
            .collect(),
        30 => times(&[ld(0), ld(1)].concat(), 4),
        31 => body(5),
        32..=37 => body(k - 23),
        38 => body(0),
        39 | 41 => [&ld(0)[..], &touch, &ld(0), &wait(40)].concat(),
        40 | 42 => [&ld(0)[..], &[NOP, NEXT_B4, WRAP_B4], &ld(0), &wait(40)].concat(),
        _ => panic!("loop {k} is not replayed"),
    }
}

/// CellGov's cycles an iteration for loop `k`.
fn cellgov_cycles(k: usize) -> f64 {
    let r = Replay {
        loop_index: k,
        words: looped(&body(k)),
        seeds: if on_r(k) { SEEDS_R } else { SEEDS },
    };
    replay(&r, 0).expect("the loop replays")
}

/// The loops of L1 hits with no touch that the test asserts, sorted:
/// - loops 0 to 8 and 31: nops before or after a multiply chain;
/// - loops 18, 20 to 22, 24 to 26 and 30: load-and-add links and their
///   parts. The replay has no loop 19, and the test leaves out loop 23.
const NO_TOUCH: [usize; 18] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 18, 20, 21, 22, 24, 25, 26, 30, 31,
];

/// The most the loops with no touch lie from the console's fastest run,
/// as a share of it. CellGov is 0% to 0.7% under the console in them.
const NO_TOUCH_GAP: f64 = 0.01;

#[test]
fn the_loops_of_l1_hits_with_no_touch_replay_within_one_percent_of_the_console() {
    const _: () = assert!(NO_TOUCH_GAP < IN_ORDER_CHASE_GAP);
    let w = console_words();
    for k in NO_TOUCH {
        assert_within(k, cellgov_cycles(k), console_cycles(&w, k), NO_TOUCH_GAP);
    }
}
