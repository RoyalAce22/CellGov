//! CellGov's PPU timing against the `ppu_issue_derat_memory` console
//! capture. Each loop loads an L1-held line H, does one access, loads H
//! again and runs a multiply chain. Each pair of loops does the same
//! access, first in 4 KB blocks that the data ERAT does not hold, then in
//! blocks that it holds:
//!
//! - loops 1 and 2: a store to an L1-held line;
//! - loops 3 and 4: a store to a line no cache holds;
//! - loops 5 and 6: a load of a line no cache holds, whose result no
//!   instruction uses;
//! - loops 7 and 8: a load of an L1-held doubleword across a 4 KB block
//!   boundary, on the chain.
//!
//! Loops 4 and 6 step through their buffer by one line, so 1 access in 32
//! misses the ERAT, in CellGov and on the console. The tests assert what
//! the ERAT miss adds to each pair.
//!
//! The replay starts with cold caches, and a store does not fill the L1.
//! The stores of loops 1 and 2 therefore hit the L2 in the replay and the
//! L1 on the console. The ERAT miss costs the console the same 23 cycles
//! for a store to an L2 line (`ppu_issue_derat_access`, loops 7 and 8).

use crate::console_ppu_issue_timing::{replay_beside_for, Replay, Seed, Sibling};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_derat_memory";

/// The loops the capture times.
const LOOPS: usize = 10;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_454d;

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
    // stdx r11,r21,r20; addis r20,r20,2; rlwinm r20,r20,0,13,31
    &[0x7d75_a12a, 0x3e94_0002, 0x5694_037e],
    // stdx r11,r22,r26; addi r26,r26,8192; rlwinm r26,r26,0,17,31
    &[0x7d76_d12a, 0x3b5a_2000, 0x575a_047e],
    // stdx r11,r23,r17; addi r17,r17,4224; rlwinm r17,r17,0,9,31
    &[0x7d77_892a, 0x3a31_1080, 0x5631_027e],
    // stdx r11,r24,r27; addi r27,r27,128; rlwinm r27,r27,0,9,31
    &[0x7d78_d92a, 0x3b7b_0080, 0x577b_027e],
    // ldx r16,r29,r19; addi r19,r19,4224; rlwinm r19,r19,0,9,31
    &[0x7e1d_982a, 0x3a73_1080, 0x5673_027e],
    // ldx r16,r30,r18; addi r18,r18,128; rlwinm r18,r18,0,9,31
    &[0x7e1e_902a, 0x3a52_0080, 0x5652_027e],
    // ldx r11,r31,r28; add r12,r10,r11; addis r28,r28,2; rlwinm r28,r28,0,13,31
    &[0x7d7f_e02a, 0x7d8a_5a14, 0x3f9c_0002, 0x579c_037e],
    // ldx r11,r9,r8; add r12,r10,r11; addi r8,r8,8192; rlwinm r8,r8,0,17,31
    &[0x7d69_402a, 0x7d8a_5a14, 0x3908_2000, 0x5508_047e],
    &[0x6000_0000, 0x3f39_0001, 0x5739_037e],
];

/// Where the replay places the probe's buffers. Each buffer but A is 64 KB
/// aligned, as on the console.
///
/// A sits 16 KB below a 64 KB boundary. That keeps H in L1 set 5 and puts
/// H's block in ERAT class 28, where the console's H is in class 0 or 16
/// and can share a class with XN's first blocks. Every pass loads H twice,
/// and one other block of H's class at most comes between, so H hits the
/// ERAT in both.
const A: u64 = 0x7f_c000;
const SK: u64 = 0x81_0000;
const SJ: u64 = 0x89_0000;
const XN: u64 = 0x8a_0000;
const XJ: u64 = 0x93_0000;
const BN: u64 = 0x100_0000;
const BS: u64 = 0x180_0000;
const LB: u64 = 0x200_0000;
const LS: u64 = 0x280_0000;
/// The offset of L1 set 37 in a buffer.
const SET: u64 = 37 * 128;

const SEEDS: &[Seed] = &[
    Seed::Gpr(9, XJ + 8188),
    Seed::Gpr(10, A + 5 * 128),
    Seed::Gpr(12, A + 5 * 128),
    Seed::Gpr(15, 1),
    Seed::Gpr(21, SK + SET),
    Seed::Gpr(22, SJ + SET),
    Seed::Gpr(23, BN),
    Seed::Gpr(24, BS),
    Seed::Gpr(29, LB),
    Seed::Gpr(30, LS),
    Seed::Gpr(31, XN + 4092),
    // Sizes the replay's memory past the buffer of LS lines.
    Seed::Ring(5, LS + 0x80_0000, 128, false),
];

/// No sibling: the loop replays alone.
const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// The iterations that each replay times. The same number of iterations
/// runs first, to warm the caches.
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

fn assert_added(miss: usize, hit: usize, name: &str) {
    let w = console_words();
    let cellgov = cellgov_cycles(miss) - cellgov_cycles(hit);
    let console = console_cycles(&w, miss) - console_cycles(&w, hit);
    assert!(
        (cellgov - console).abs() <= ADDED_GAP,
        "{name}: loops {miss} and {hit}: the ERAT miss adds {cellgov:.2} cycles to CellGov's \
         pass and {console:.2} to the console's, more than {ADDED_GAP} apart",
    );
}

/// Each row is a case: its name, the loop that misses the ERAT and the
/// loop that hits it. The rows follow the order of the missing loop.
#[test]
fn an_erat_miss_adds_the_console_cost_in_each_access() {
    const ROWS: &[(&str, usize, usize)] = &[
        ("a store to an L1 line", 1, 2),
        ("a load of a line no cache holds", 5, 6),
        ("a load across a block boundary, both blocks", 7, 8),
    ];
    for &(name, miss, hit) in ROWS {
        assert_added(miss, hit, name);
    }
}

/// The ERAT miss of a store to a line no cache holds costs the console
/// more than one of a store to an L2 line, which `ppu_issue_derat_access`
/// shows, and CellGov charges both alike.
#[test]
fn cellgov_charges_a_store_to_a_line_no_cache_holds_less_than_the_console() {
    let w = console_words();
    let cellgov = cellgov_cycles(3) - cellgov_cycles(4);
    let console = console_cycles(&w, 3) - console_cycles(&w, 4);
    assert!(
        console - cellgov > ADDED_GAP && console - cellgov < 2.0 * ADDED_GAP,
        "the ERAT miss adds {cellgov:.2} cycles to CellGov's pass and {console:.2} to \
         the console's"
    );
}
