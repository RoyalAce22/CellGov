//! CellGov's PPU timing against the `ppu_issue_touch_revisit_lines`
//! console capture. The capture times a chase through memory in line
//! order. T is a touch of the line the next load reads, R(k) touches the
//! first k of eight revisit-buffer lines in that line's L1 set, the same
//! k at each visit to it, and R is R(8). S(n) is n touches of other lines
//! of the set, each of which misses the L1. Pj loads revisit line j after
//! the load, and PC loads the line the load read:
//!
//! - loop 0: T, the load;
//! - loops 1 to 20: T, R(k), T, S(n), the load, for k from 4 to 7 and n
//!   from 0 to 4;
//! - loops 21 and 22: T, R, T, S(n), the load, for n of 1 and 2;
//! - loops 23 to 40: T, R, the load, then Pj for j from 0 to 7 or PC,
//!   without and then with a second T;
//! - loops 41 and 42: the passes of loops 23 to 40 with no load after;
//! - loops 43 to 45: R(k), the load, for k of 4, 5 and 7;
//! - loops 46 and 47: T, R, the load, without and then with a second T.
//!
//! On the console, a second T and S(n) after R(k) free the load for one
//! n of each k. With one or two touches more, the load costs more again.
//! CellGov frees the load from one touch later for each k, and keeps it
//! freed with a touch or two more. The capture does not settle the
//! cause. Either the console misses one more revisited line at each
//! visit, or it counts one more touch.

use crate::console_ppu_issue_timing::{replay, Replay, Seed};
use crate::console_ppu_issue_touch_set_pressure::{
    looped, CONFLICT, DCBT_R10, GROUP_BITS, IN_BUFFER, IN_GROUP, LD, MEM_RING, NEXT_IN_SET,
    SET_BITS,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_touch_revisit_lines";

/// The loops the capture times.
const LOOPS: usize = 48;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5052_564c;

/// The runs of each loop on the console.
const REPS: u64 = 9;

/// log2 of each loop's iterations on the console.
const ITERATIONS_LOG2: u32 = 12;

/// `dcbt 0, r4`: the line the next load reads.
const T: u32 = 0x7c00_222c;
/// `ori 0, 0, 0`.
const NOP: u32 = 0x6000_0000;
/// `add r10, r10, r19`: the revisit buffer's line in r4's L1 set.
const IN_REVISIT: u32 = 0x7d4a_9a14;

/// `mr r14, r4`, then r12 = the revisit buffer's line 4 in r4's set:
/// `rlwinm r12, r4, 0, 19, 24`, `add r12, r12, r19` and twice
/// `addi r12, r12, 16384`.
const SAVE: [u32; 5] = [
    0x7c8e_2378,
    0x548c_04f0,
    0x7d8c_9a14,
    0x398c_4000,
    0x398c_4000,
];
/// `xor r5, r4, r4`.
const ZERO_R5: u32 = 0x7c85_2278;
/// `add r5, r5, r12`.
const AT_R12: u32 = 0x7ca5_6214;
/// `add r5, r5, r14`.
const AT_R14: u32 = 0x7ca5_7214;
/// `xor r5, r5, r5`, then `add r4, r4, r5`: the next pass waits for r5.
const USE_R5: [u32; 2] = [0x7ca5_2a78, 0x7c84_2a14];
/// `ld r5, 0(r5)`; the low 16 bits hold the displacement.
const LD_R5: u32 = 0xe8a5_0000;

/// Where the replay places the 64 KB revisit buffer.
const REVISIT: u64 = 0xa0_0000;

const SEEDS: &[Seed] = &[
    Seed::Ring(4, MEM_RING, 8 * 1024 * 1024, false),
    Seed::Gpr(19, REVISIT),
    Seed::Gpr(20, CONFLICT),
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
        (REPS, u64::from(ITERATIONS_LOG2))
    );
    words
}

/// Loop `k`'s fastest run, in core cycles a load.
fn console_cycles(words: &[u64], k: usize) -> f64 {
    (words[2 * k] * PPU_CYCLES_PER_TB_TICK) as f64 / (1u64 << ITERATIONS_LOG2) as f64
}

/// `n` touches of the next lines in r4's L1 set from r10.
fn more(n: usize) -> Vec<u32> {
    (0..n).flat_map(|_| [DCBT_R10, NEXT_IN_SET]).collect()
}

/// S(n): touches of `n` conflict-buffer lines in r4's L1 set.
fn same(n: usize) -> Vec<u32> {
    [vec![SET_BITS, GROUP_BITS, IN_GROUP, IN_BUFFER], more(n)].concat()
}

/// R(k): touches of the first `k` revisit-buffer lines in r4's L1 set.
fn revisit(k: usize) -> Vec<u32> {
    [vec![SET_BITS, IN_REVISIT], more(k)].concat()
}

/// Pj: a load of revisit line `j` of the set the pass visited.
fn read_line(j: usize) -> Vec<u32> {
    let displacement = (8192 * (j as i32 - 4)) as u32 & 0xffff;
    [vec![ZERO_R5, AT_R12, LD_R5 | displacement], USE_R5.to_vec()].concat()
}

/// PC: a load of the line the pass's load read.
fn read_chased() -> Vec<u32> {
    [vec![ZERO_R5, AT_R14, LD_R5 | 8], USE_R5.to_vec()].concat()
}

/// The word before the load: a second T, or a `nop` in its place.
fn last(again: bool) -> u32 {
    if again {
        T
    } else {
        NOP
    }
}

/// Loop `k`'s body, in the probe's order.
fn body(k: usize) -> Vec<u32> {
    let saved = |again: bool| [SAVE.to_vec(), vec![T], revisit(8), vec![last(again), LD]].concat();
    match k {
        0 => vec![T, NOP, LD],
        1..=20 => {
            let (r, n) = (4 + (k - 1) / 5, (k - 1) % 5);
            [vec![T], revisit(r), vec![T], same(n), vec![NOP, LD]].concat()
        }
        21 | 22 => [vec![T], revisit(8), vec![T], same(k - 20), vec![NOP, LD]].concat(),
        23..=38 => [saved(k >= 31), read_line((k - 23) % 8)].concat(),
        39 | 40 => [saved(k == 40), read_chased()].concat(),
        41 | 42 => saved(k == 42),
        43..=45 => [revisit([4, 5, 7][k - 43]), vec![LD]].concat(),
        _ => [vec![T], revisit(8), vec![last(k == 47), LD]].concat(),
    }
}

/// CellGov's cycles a load for loop `k`.
fn cellgov_cycles(k: usize) -> f64 {
    let r = Replay {
        loop_index: k,
        words: looped(&body(k)),
        seeds: SEEDS,
    };
    replay(&r, 0).expect("the loop replays")
}

/// The cycles above loop 0 that a freed load may take: about one reload
/// of an L2-held line.
const FREED_MARGIN: f64 = 48.0;

/// For each k of R(k) from 4 to 8, the loops of T, R(k), T, S(n), the
/// load, by n from 0.
///
/// For k of 8, the loop for n of 0 is loop 47: T, R, T, the load. It
/// has no S(0) set-up and no `nop` before the load.
const BY_TOUCHES: [&[usize]; 5] = [
    &[1, 2, 3, 4, 5],
    &[6, 7, 8, 9, 10],
    &[11, 12, 13, 14, 15],
    &[16, 17, 18, 19, 20],
    &[47, 21, 22],
];

/// For each k of R(k) from 4 to 8, the one count of touches after the
/// second touch that frees the console's load.
const CONSOLE_FREED_AT: [usize; 5] = [2, 2, 1, 1, 0];

/// For each k of R(k) from 4 to 8, each count of touches after the
/// second touch that frees CellGov's load. CellGov frees it one touch
/// later than the console, and keeps it freed with one or two touches
/// more, where the console's load costs more again.
const CELLGOV_FREED_AT: [&[usize]; 5] = [&[3, 4], &[3, 4], &[2, 3, 4], &[2, 3], &[1, 2]];

/// Each count of touches after the second touch that frees a load, from
/// the cycles of the loops of one k of [`BY_TOUCHES`].
fn freed_at(alone: f64, cycles: impl Iterator<Item = f64>) -> Vec<usize> {
    cycles
        .enumerate()
        .filter(|&(_, c)| c <= alone + FREED_MARGIN)
        .map(|(n, _)| n)
        .collect()
}

#[test]
fn a_second_touch_after_r_of_k_frees_the_console_load_at_one_count_and_cellgovs_from_one_touch_later(
) {
    let w = console_words();
    let console: Vec<Vec<usize>> = BY_TOUCHES
        .iter()
        .map(|ks| {
            freed_at(
                console_cycles(&w, 0),
                ks.iter().map(|&k| console_cycles(&w, k)),
            )
        })
        .collect();
    assert_eq!(
        console,
        CONSOLE_FREED_AT.map(|n| vec![n]),
        "console: the touches after the second touch that free the load, k = 4 to 8"
    );
    let alone = cellgov_cycles(0);
    let cellgov: Vec<Vec<usize>> = BY_TOUCHES
        .iter()
        .map(|ks| freed_at(alone, ks.iter().map(|&k| cellgov_cycles(k))))
        .collect();
    assert_eq!(
        cellgov,
        CELLGOV_FREED_AT.map(<[usize]>::to_vec),
        "CellGov: the touches after the second touch that free the load, k = 4 to 8, \
         changed; assert them against the console's"
    );
    for (k, (cellgov, console)) in CELLGOV_FREED_AT.iter().zip(CONSOLE_FREED_AT).enumerate() {
        assert_eq!(cellgov[0], console + 1, "k = {}: one touch later", k + 4);
    }
}
