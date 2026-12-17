//! CellGov's PPU timing against the `ppu_issue_derat_cacheops` console
//! capture. Each loop loads an L1-held line H, runs one cache-block
//! instruction, one touch or both, loads H again and runs a multiply
//! chain. Each pair of loops runs the same body, first in 4 KB blocks that
//! the data ERAT does not hold, then in blocks that it holds:
//!
//! - loops 1 and 2: a touch alone;
//! - loops 3 to 18: `dcbz`, `dcbf`, `dcbst` and `icbi`, each alone and
//!   then with a touch of the same block right after it.
//!
//! The tests assert what the ERAT miss adds to each pair.

use crate::console_ppu_issue_timing::{replay_beside_for, Replay, Seed, Sibling};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_derat_cacheops";

/// The loops the capture times.
const LOOPS: usize = 20;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5050_434f;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `ld r11, 0(r12)`, `add r12, r10, r11`: the L1-held line H.
const P: [u32; 2] = [0xe96c_0000, 0x7d8a_5a14];
/// `mulld r12, r12, r15`, with r15 = 1.
const MULLD: u32 = 0x7d8c_79d2;

const NOP: u32 = 0x6000_0000;
/// `addis r25,r25,1; rlwinm r25,r25,0,13,31`: no site.
const AN: [u32; 2] = [0x3f39_0001, 0x5739_037e];
/// `addis r20,r20,2; rlwinm r20,r20,0,13,31`: the next site of M.
const AM: [u32; 2] = [0x3e94_0002, 0x5694_037e];
/// `addi r26,r26,8192; rlwinm r26,r26,0,17,31`: the next site of J.
const AJ: [u32; 2] = [0x3b5a_2000, 0x575a_047e];
/// `dcbt r22,r20` and `dcbt r24,r26`: the touched line of an M or J site.
const TM: u32 = 0x7c16_a22c;
const TJ: u32 = 0x7c18_d22c;

/// Each cache-block instruction on the line of an M site (`<op> r21,r20`)
/// and of a J site (`<op> r23,r26`): `dcbz`, `dcbf`, `dcbst`, `icbi`.
const OPS: [(u32, u32); 4] = [
    (0x7c15_a7ec, 0x7c17_d7ec),
    (0x7c15_a0ac, 0x7c17_d0ac),
    (0x7c15_a06c, 0x7c17_d06c),
    (0x7c15_a7ac, 0x7c17_d7ac),
];

/// Loop `k`'s two words before its advance, and its advance.
fn access(k: usize) -> ([u32; 2], [u32; 2]) {
    match k {
        0 | 19 => ([NOP, NOP], AN),
        1 => ([NOP, TM], AM),
        2 => ([NOP, TJ], AJ),
        _ => {
            let (on_m, on_j) = OPS[(k - 3) / 4];
            let (op, touch, advance) = if (k - 3).is_multiple_of(2) {
                (on_m, TM, AM)
            } else {
                (on_j, TJ, AJ)
            };
            let second = if (k - 3) % 4 < 2 { NOP } else { touch };
            ([op, second], advance)
        }
    }
}

/// Where the replay places the probe's buffers, each 64 KB aligned except
/// A, whose block shares no ERAT class with a site's.
const A: u64 = 0x7f_c000;
const M: u64 = 0x100_0000;
const J: u64 = 0x90_0000;

const SEEDS: &[Seed] = &[
    Seed::Gpr(10, A + 5 * 128),
    Seed::Gpr(12, A + 5 * 128),
    Seed::Gpr(15, 1),
    Seed::Gpr(21, M + 0x3000),
    Seed::Gpr(22, M + 0x3800),
    Seed::Gpr(23, J + 0x1000),
    Seed::Gpr(24, J + 0x1800),
    // Sizes the replay's memory past M.
    Seed::Ring(5, M + 0x10_0000, 128, false),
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
    let (pair, advance) = access(k);
    let mut words = [&P[..], &pair, &advance, &P, &[MULLD; 40]].concat();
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

/// Each row is a case: its name, the loop that misses the ERAT and the
/// loop that hits it. The rows follow the order of the missing loop.
#[test]
fn an_erat_miss_adds_the_console_cost_to_each_cache_block_instruction() {
    const ROWS: &[(&str, usize, usize)] = &[
        ("a touch", 1, 2),
        ("a dcbz", 3, 4),
        ("a dcbz and a touch of its block", 5, 6),
        ("a dcbf", 7, 8),
        ("a dcbf and a touch of its block", 9, 10),
        ("a dcbst", 11, 12),
        ("a dcbst and a touch of its block", 13, 14),
        ("an icbi", 15, 16),
        ("an icbi and a touch of its block", 17, 18),
    ];
    let w = console_words();
    for &(name, miss, hit) in ROWS {
        let cellgov = cellgov_cycles(miss) - cellgov_cycles(hit);
        let console = console_cycles(&w, miss) - console_cycles(&w, hit);
        assert!(
            (cellgov - console).abs() <= ADDED_GAP,
            "{name}: loops {miss} and {hit}: the ERAT miss adds {cellgov:.2} cycles to \
             CellGov's pass and {console:.2} to the console's, more than {ADDED_GAP} apart",
        );
    }
}
