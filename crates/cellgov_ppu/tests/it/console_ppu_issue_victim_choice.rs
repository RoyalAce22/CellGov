//! CellGov's PPU timing against the `ppu_issue_victim_choice` console
//! capture. Each pass loads lines B0 to B3 of one L1 set, so B0 becomes
//! the set's next victim, then does one of these:
//!
//! - nothing;
//! - a touch of a memory line of the set in a new 4 KB block;
//! - that touch, then a hit on B0, B1 or B3 on the chain, or on B0 off
//!   the chain.
//!
//! It then waits past the touch reload's return, loads B0, B1, B2 or
//! B3, and loads lines E0 to E3 of the set, so the next pass starts
//! with the same lines. On the console, the load after the return
//! misses only B0, with or without a hit before the return. The hit
//! adds about 1 cycle, and the touch adds 32 for its ERAT miss.

use crate::console_ppu_issue_timing::{replay_beside_for, Replay, Seed, Sibling};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_victim_choice";

/// The loops the capture times.
const LOOPS: usize = 24;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_5643;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `ld r11, k(r12)`: B0 to B3, 8 KB apart in one L1 set.
const LD_B: [u32; 4] = [0xe96c_0000, 0xe96c_2000, 0xe96c_4000, 0xe96c_6000];
/// `add r12, r10, r11`: B0 again, after the load returns.
const ADD_B0: u32 = 0x7d8a_5a14;
/// `ld r11, k(r16)`: E0 to E3.
const LD_E: [u32; 4] = [0xe970_0000, 0xe970_2000, 0xe970_4000, 0xe970_6000];
/// `add r16, r17, r11`: E0 again, after the load returns.
const ADD_E0: u32 = 0x7e11_5a14;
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

/// Where the replay places the probe's three buffers.
const B_BUF: u64 = 0x80_0000;
const E_BUF: u64 = 0x90_0000;
const FAR: u64 = 0x100_0000;
/// The offset of the L1 set, 37, in a line address.
const SET_OFF: u64 = 37 * 128;

const SEEDS: &[Seed] = &[
    Seed::Gpr(10, B_BUF + SET_OFF),
    Seed::Gpr(12, B_BUF + SET_OFF),
    Seed::Gpr(15, 1),
    Seed::Gpr(16, E_BUF + SET_OFF),
    Seed::Gpr(17, E_BUF + SET_OFF),
    Seed::Gpr(24, FAR + 0x8000 + SET_OFF),
    Seed::Gpr(25, 0),
    // Sizes the replay's memory past the buffer of B4 lines.
    Seed::Ring(30, FAR + 0x90_0000, 0x10_0000, false),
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

/// Loop `k`'s body, in the probe's order: B0 to B3, what loop `k / 4`
/// does after them, a wait, a load of B(`k % 4`), then E0 to E3.
fn body(k: usize) -> Vec<u32> {
    let touch = [DCBT_B4, NEXT_B4, WRAP_B4];
    let no_touch = [NOP, NEXT_B4, WRAP_B4];
    let ld = |i: usize| [LD_B[i], ADD_B0];
    let after: Vec<u32> = match k / 4 {
        0 => [&no_touch[..], &[NOP, NOP]].concat(),
        1 => [&touch[..], &[NOP, NOP]].concat(),
        2 => [&touch[..], &ld(0)].concat(),
        3 => [&touch[..], &ld(1)].concat(),
        4 => [&touch[..], &ld(3)].concat(),
        5 => [&touch[..], &[LD_B0_OFF_CHAIN, NOP]].concat(),
        _ => panic!("loop {k} is not in the capture"),
    };
    let chain: Vec<u32> = (0..4).flat_map(ld).collect();
    let flush: Vec<u32> = LD_E.iter().flat_map(|&l| [l, ADD_E0]).collect();
    [
        &chain[..],
        &after,
        &[MULLD; 56],
        &ld(k % 4),
        &[MULLD; 8],
        &flush,
    ]
    .concat()
}

/// CellGov's cycles an iteration for loop `k`.
fn cellgov_cycles(k: usize) -> f64 {
    let r = Replay {
        loop_index: k,
        words: looped(&body(k)),
        seeds: SEEDS,
    };
    replay_beside_for(&r, 0, &ALONE, ITERATIONS).expect("the loop replays")
}

/// The most cycles by which what a loop's touch and hit add to CellGov's
/// pass may differ from what they add to the console's. CellGov's pass
/// is about 167 cycles shorter in every loop, because its links of a
/// load and an `add` are shorter; the difference to the loop with no
/// touch cancels that.
const ADDED_GAP: f64 = 4.0;

#[test]
fn a_hit_before_a_touch_reload_returns_keeps_no_line_and_waits_for_nothing() {
    let w = console_words();
    let none: Vec<(f64, f64)> = (0..4)
        .map(|j| (cellgov_cycles(j), console_cycles(&w, j)))
        .collect();
    for k in 4..LOOPS {
        let (cellgov_none, console_none) = none[k % 4];
        let cellgov = cellgov_cycles(k) - cellgov_none;
        let console = console_cycles(&w, k) - console_none;
        assert!(
            (cellgov - console).abs() <= ADDED_GAP,
            "loop {k}: the touch and what follows it add {cellgov:.2} cycles to CellGov's \
             pass and {console:.2} to the console's, more than {ADDED_GAP} apart",
        );
    }
}

/// No sibling: the loop replays alone.
const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// Iterations each replay times, after as many that warm it. Each pass
/// repeats the one before after a few passes; 512 iterations take the
/// test past its time budget.
const ITERATIONS: u64 = 64;
