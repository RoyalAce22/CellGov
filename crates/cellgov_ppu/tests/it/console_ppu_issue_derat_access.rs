//! CellGov's PPU timing against the `ppu_issue_derat_access` console
//! capture. Each loop loads an L1-held line H, does one access, loads H
//! again and runs a multiply chain. Each pair of loops does the same
//! access, first in a 4 KB block that the data ERAT does not hold, then
//! in a block that it holds:
//!
//! - loops 1 and 2: a load of an L2 line on the chain;
//! - loops 3 and 4: a load of an L2 line whose result no instruction uses;
//! - loops 5 and 6: a load of an L1 line on the chain;
//! - loops 7 and 8: a store to an L2 line.
//!
//! The test asserts what the ERAT miss adds to each pair.

use crate::console_ppu_issue_timing::{replay_beside_for, Replay, Seed, Sibling};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_derat_access";

/// The loops the capture times.
const LOOPS: usize = 10;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_4541;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `ld r11, 0(r12)`, `add r12, r10, r11`: the L1-held line H.
const P: [u32; 2] = [0xe96c_0000, 0x7d8a_5a14];
/// `mulld r12, r12, r15`, with r15 = 1.
const MULLD: u32 = 0x7d8c_79d2;

/// The access each loop does between its two loads of H.
const ACCESSES: [&[u32]; LOOPS] = [
    // nop; addis r25,r25,1; rlwinm r25,r25,0,13,31
    &[0x6000_0000, 0x3f39_0001, 0x5739_037e],
    // ldx r11,r21,r20; add r12,r10,r11; addis r20,r20,1; rlwinm r20,r20,0,13,31
    &[0x7d75_a02a, 0x7d8a_5a14, 0x3e94_0001, 0x5694_037e],
    // ldx r11,r22,r26; add r12,r10,r11; addi r26,r26,8192; rlwinm r26,r26,0,16,31
    &[0x7d76_d02a, 0x7d8a_5a14, 0x3b5a_2000, 0x575a_043e],
    // ldx r16,r21,r20; addis r20,r20,1; rlwinm r20,r20,0,13,31
    &[0x7e15_a02a, 0x3e94_0001, 0x5694_037e],
    // ldx r16,r22,r26; addi r26,r26,8192; rlwinm r26,r26,0,16,31
    &[0x7e16_d02a, 0x3b5a_2000, 0x575a_043e],
    // ldx r11,r29,r19; add r12,r10,r11; addis r19,r19,2; rlwinm r19,r19,0,13,31
    &[0x7d7d_982a, 0x7d8a_5a14, 0x3e73_0002, 0x5673_037e],
    // ldx r11,r30,r18; add r12,r10,r11; addi r18,r18,8192; rlwinm r18,r18,0,17,31
    &[0x7d7e_902a, 0x7d8a_5a14, 0x3a52_2000, 0x5652_047e],
    // stdx r11,r23,r17; addis r17,r17,1; rlwinm r17,r17,0,13,31
    &[0x7d77_892a, 0x3e31_0001, 0x5631_037e],
    // stdx r11,r24,r27; addi r27,r27,8192; rlwinm r27,r27,0,16,31
    &[0x7d78_d92a, 0x3b7b_2000, 0x577b_043e],
    &[0x6000_0000, 0x3f39_0001, 0x5739_037e],
];

/// Where the replay places the probe's buffers, each 64 KB aligned.
const A: u64 = 0x80_0000;
const N: u64 = 0x100_0000;
const M: u64 = 0x108_0000;
const K: u64 = 0x110_0000;
const J: u64 = 0x118_0000;
const SN: u64 = 0x120_0000;
const SM: u64 = 0x128_0000;
/// The offset of L1 set 37 in a buffer.
const SET: u64 = 37 * 128;

const SEEDS: &[Seed] = &[
    Seed::Gpr(10, A + 5 * 128),
    Seed::Gpr(12, A + 5 * 128),
    Seed::Gpr(15, 1),
    Seed::Gpr(21, N + SET),
    Seed::Gpr(22, M + SET),
    Seed::Gpr(23, SN + SET),
    Seed::Gpr(24, SM + SET),
    Seed::Gpr(29, K + SET),
    Seed::Gpr(30, J + SET),
    // Sizes the replay's memory past the buffer of SM lines.
    Seed::Ring(31, SM + 0x1_0000, 128, false),
];

/// No sibling: the loop replays alone.
const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// The iterations that each replay times: eight rounds of the 8 lines of
/// N or M. The same number of iterations runs first, to warm the caches.
const ITERATIONS: u64 = 64;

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

/// Loop `k`'s fastest run, in core cycles per iteration.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// CellGov's cycles per iteration for loop `k`.
fn cellgov_cycles(k: usize) -> f64 {
    let mut words = [&P[..], ACCESSES[k], &P, &[MULLD; 40]].concat();
    words.push(0x4200_0000 | ((4 * words.len() as u32).wrapping_neg() & 0xfffc));
    let r = Replay {
        loop_index: k,
        words: Box::leak(words.into_boxed_slice()),
        seeds: SEEDS,
    };
    replay_beside_for(&r, 0, &ALONE, ITERATIONS).expect("the loop replays")
}

/// The most cycles by which what an ERAT miss adds to CellGov's pass may
/// differ from what it adds to the console's.
const ADDED_GAP: f64 = 4.0;

#[test]
fn a_load_or_store_adds_its_erat_miss_in_a_block_the_erat_does_not_hold() {
    let w = console_words();
    for (miss, hit) in [(1, 2), (3, 4), (5, 6), (7, 8)] {
        let cellgov = cellgov_cycles(miss) - cellgov_cycles(hit);
        let console = console_cycles(&w, miss) - console_cycles(&w, hit);
        assert!(
            (cellgov - console).abs() <= ADDED_GAP,
            "loops {miss} and {hit}: the ERAT miss adds {cellgov:.2} cycles to CellGov's \
             pass and {console:.2} to the console's, more than {ADDED_GAP} apart",
        );
    }
}
