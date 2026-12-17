//! CellGov's PPU timing against the `ppu_issue_derat_shared` console
//! capture: whether the two PPE threads share the ways of the data ERAT.
//!
//! Each loop of the main thread loads an L1-held line H, does one access,
//! loads H again and runs a multiply chain:
//!
//! - loop 0: no access;
//! - loop 1: a load of two blocks of ERAT class K in turn;
//! - loop 2: a load of the first of those blocks;
//! - loop 3: a load of two blocks of class E in turn.
//!
//! Each loop runs alone and beside a sibling thread that loads, over and
//! over, one or two blocks of class K or of class S, or the main
//! thread's first block. Every line the two threads load is in the L1.

use crate::console_ppu_issue_timing::{replay_measured_for, Replay, Seed, Sibling};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_DERAT_MISS_CYCLES};

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_derat_shared";

/// The payload's words, and the word it ends with when the probe wrote
/// every word.
const WORDS: usize = 138;
const DONE: u64 = 0x5044_4553;

/// The probe's phases, and the main thread's loops in each.
const PHASES: usize = 6;
const LOOPS: usize = 4;

/// The runs of each loop, and the iterations of each run.
const REPS: u64 = 9;
const ITER: f64 = 1024.0;

/// The thread exit value each sibling passes.
const SIBLING_EXIT: u64 = 0x5157;

/// Where the payload's per-phase words start.
const W_CREATE: usize = 108;
const W_JOIN: usize = 114;
const W_EXIT: usize = 120;
const W_STARTED: usize = 126;
const W_SUM: usize = 132;

/// The phases, by what the sibling loads.
const ALONE: usize = 0;
/// One block of class S.
const OTHER_CLASS: usize = 1;
/// One block of class K that the main thread does not load.
const THIRD_BLOCK: usize = 2;
/// The main thread's first block.
const SAME_BLOCK: usize = 3;
/// Two blocks of class K in turn.
const TWO_BLOCKS: usize = 4;
/// Two blocks of class S in turn.
const TWO_OTHER: usize = 5;

/// The loops that access memory.
const TWO_OF_CLASS: usize = 1;
const ONE_OF_CLASS: usize = 2;
const OTHER_LOOP: usize = 3;

/// `ld r11, 0(r12)`, `add r12, r10, r11`: the L1-held line H.
const P: [u32; 2] = [0xe96c_0000, 0x7d8a_5a14];
/// `mulld r12, r12, r15`, with r15 = 1.
const MULLD: u32 = 0x7d8c_79d2;

/// The access each loop does between its two loads of H.
const ACCESSES: [&[u32]; LOOPS] = [
    // nop; addis r25,r25,1; rlwinm r25,r25,0,13,31
    &[0x6000_0000, 0x3f39_0001, 0x5739_037e],
    // ldx r11,r29,r19; add r12,r10,r11; addis r19,r19,2; rlwinm r19,r19,0,14,31
    &[0x7d7d_982a, 0x7d8a_5a14, 0x3e73_0002, 0x5673_03be],
    // ldx r11,r29,r17; add r12,r10,r11; addis r17,r17,2; rlwinm r17,r17,0,15,31
    &[0x7d7d_882a, 0x7d8a_5a14, 0x3e31_0002, 0x5631_03fe],
    // ldx r11,r30,r18; add r12,r10,r11; addis r18,r18,2; rlwinm r18,r18,0,14,31
    &[0x7d7e_902a, 0x7d8a_5a14, 0x3e52_0002, 0x5652_03be],
];

/// Where the replay places the probe's buffers. As in the built probe,
/// address bit 16 is 0 in A and 1 in C, so H is in class 3 and classes
/// K, S and E are 17, 18 and 19.
const A: u64 = 0x80_0000;
const C: u64 = 0x101_0000;
/// The main thread's line in each block, and the sibling's.
const MAIN_LINE: u64 = 37 * 128;
const SIBLING_LINE: u64 = 38 * 128;

const SEEDS: &[Seed] = &[
    Seed::Gpr(10, A + 0x3000 + 5 * 128),
    Seed::Gpr(12, A + 0x3000 + 5 * 128),
    Seed::Gpr(15, 1),
    Seed::Gpr(29, C + MAIN_LINE),
    Seed::Gpr(30, C + 0x2000 + MAIN_LINE),
    // Sizes the replay's memory past buffer C.
    Seed::Ring(31, C + 0x8_0000, 128, false),
];

/// The iterations that each replay times. The same number of iterations
/// runs first, to warm the caches.
const ITERATIONS: u64 = 32;

/// The console's payload as big-endian words.
fn console() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * WORDS);
    let w: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    assert_eq!(w[WORDS - 1], DONE, "the probe wrote every word");
    assert_eq!(w[W_SUM + 1], REPS, "nine runs a loop");
    assert_eq!(w[W_SUM + 2], 0, "every buffer is 64 KB aligned");
    assert_eq!(w[W_STARTED], 0, "phase 0 runs no sibling");
    for phase in 1..PHASES {
        assert_eq!(
            w[W_CREATE + phase],
            0,
            "the sibling of phase {phase} was created"
        );
        assert_eq!(w[W_JOIN + phase], 0, "the sibling of phase {phase} joined");
        assert_eq!(
            w[W_EXIT + phase],
            SIBLING_EXIT,
            "the sibling of phase {phase} exited"
        );
        assert_eq!(w[W_STARTED + phase], 1, "the sibling of phase {phase} ran");
    }
    w
}

/// Loop `l`'s cycles per iteration in its fastest run beside the sibling of
/// `phase`, on the console.
fn fastest(w: &[u64], phase: usize, l: usize) -> f64 {
    (w[2 * (LOOPS * phase + l)] * PPU_CYCLES_PER_TB_TICK) as f64 / ITER
}

/// The `bdnz` that branches back over `n` words.
fn bdnz_back(n: usize) -> u32 {
    0x4200_0000 | ((-4 * n as i32) as u32 & 0xFFFC)
}

/// The replay of loop `l`, as the probe builds it.
fn main_replay(l: usize) -> Replay {
    let mut words = [&P[..], ACCESSES[l], &P, &[MULLD; 40]].concat();
    words.push(bdnz_back(words.len()));
    Replay {
        loop_index: l,
        words: Box::leak(words.into_boxed_slice()),
        seeds: SEEDS,
    }
}

/// The sibling's pass of `phase`, as the probe builds it: four loads from
/// r8 plus r9, with r9 stepping 128 KB and masked to one block or two.
fn sibling(phase: usize) -> Sibling {
    let mask = if phase >= TWO_BLOCKS {
        0x5529_03be
    } else {
        0x5529_03fe
    };
    // ldx r15,r8,r9; addis r9,r9,2; rlwinm r9,r9,0,mb,31
    let mut words = [0x7de8_482a, 0x3d29_0002, mask].repeat(4);
    words.push(bdnz_back(words.len()));
    // Line 38 is in the block at C + 0x1000, of class K.
    let mut base = C + SIBLING_LINE;
    if matches!(phase, OTHER_CLASS | TWO_OTHER) {
        base += 0x1000;
    }
    if matches!(phase, THIRD_BLOCK | TWO_BLOCKS | TWO_OTHER) {
        base += 0x4_0000;
    }
    Sibling {
        words: Box::leak(words.into_boxed_slice()),
        seeds: Box::leak(vec![Seed::Gpr(8, base), Seed::Gpr(9, 0)].into_boxed_slice()),
    }
}

/// Loop `l`'s cycles per iteration in CellGov beside the sibling of
/// `phase`, or alone for phase 0.
fn cellgov(phase: usize, l: usize) -> f64 {
    let beside = usize::from(phase != ALONE);
    replay_measured_for(
        &main_replay(l),
        beside,
        &sibling(phase.max(OTHER_CLASS)),
        ITERATIONS,
    )
    .unwrap_or_else(|| panic!("loop {l} beside phase {phase} faults"))
    .cycles
}

/// The cycles above which a loop's extra cost beside a sibling counts as
/// a data ERAT miss each iteration: half a miss alone.
const MISS_FLOOR: f64 = PPU_DERAT_MISS_CYCLES as f64 / 2.0;

/// A loop beside a sibling, the phase whose sibling loads the same way in
/// another class, and whether the console's loop misses the ERAT each
/// iteration beside the first sibling and not beside the second.
type Row = (usize, usize, usize, bool);

#[test]
fn a_sibling_s_entries_take_the_ways_of_a_class_as_on_the_console() {
    let w = console();
    let rows: [Row; 7] = [
        // Three blocks of class K: the main thread's two and the sibling's.
        (THIRD_BLOCK, TWO_OF_CLASS, OTHER_CLASS, true),
        (THIRD_BLOCK, ONE_OF_CLASS, OTHER_CLASS, false),
        // The sibling's entry for the main thread's block is its own.
        (SAME_BLOCK, TWO_OF_CLASS, OTHER_CLASS, true),
        (SAME_BLOCK, ONE_OF_CLASS, OTHER_CLASS, false),
        // The sibling's two blocks of class K leave none for the main thread.
        (TWO_BLOCKS, TWO_OF_CLASS, TWO_OTHER, true),
        (TWO_BLOCKS, ONE_OF_CLASS, TWO_OTHER, true),
        (TWO_BLOCKS, OTHER_LOOP, TWO_OTHER, false),
    ];
    for (phase, l, control, misses) in rows {
        let c = fastest(&w, phase, l) - fastest(&w, control, l);
        let m = cellgov(phase, l) - cellgov(control, l);
        assert_eq!(
            (c > MISS_FLOOR, m > MISS_FLOOR),
            (misses, misses),
            "loop {l} beside phase {phase} takes {c:.1} cycles more than beside phase \
             {control} on the console, {m:.1} in CellGov"
        );
    }
}

/// The fewest cycles by which a miss beside a sibling of hits costs the
/// console more than it costs the model.
const MISS_GAP: f64 = 10.0;

/// The model charges a miss beside a sibling what it charges alone. On the
/// console, a miss beside a sibling whose loads hit costs about 40 to 48
/// cycles, against 27 alone.
#[test]
fn a_miss_beside_a_sibling_of_hits_costs_the_console_more_than_the_model() {
    let w = console();
    for phase in [THIRD_BLOCK, SAME_BLOCK] {
        let c = fastest(&w, phase, TWO_OF_CLASS) - fastest(&w, OTHER_CLASS, TWO_OF_CLASS);
        let m = cellgov(phase, TWO_OF_CLASS) - cellgov(OTHER_CLASS, TWO_OF_CLASS);
        assert!(
            c - m >= MISS_GAP,
            "beside phase {phase} a miss costs the console {c:.1} cycles, CellGov {m:.1}"
        );
    }
}
