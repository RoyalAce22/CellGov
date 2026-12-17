//! CellGov's PPU timing against the `ppu_issue_store_class_lockstep`
//! console capture: whether a store miss that waits for the sibling
//! thread's store miss in its L2 congruence class holds the L2 store
//! queue.
//!
//! The two threads hand off each iteration through a flag. The sibling
//! runs one store miss, or none, then stores the flag. The main thread
//! sees the flag, then runs its stores and a `sync`. So the sibling's
//! store starts at the same point before every timed set of stores.
//!
//! The console's time covers the main thread's stores and `sync`. A
//! replay's time covers the whole iteration, so the tests compare steps
//! between store sets and between sibling modes.

use crate::console_ppu_issue_timing::{
    replay_beside_for, Replay, Seed, Sibling, CLASS_WINDOW_HALF as TELL,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_store_class_lockstep";

/// The payload's words, and the word it ends with when the probe wrote
/// every word.
const WORDS: usize = 71;
const DONE: u64 = 0x5053_434c;

/// The iterations of a run.
const ITER: f64 = 64.0;

/// The first line the main thread stores to, in the replay's memory.
const X: u64 = 0x8000;

/// The lines: A, A' and S share A's L2 congruence class; B, C and T are in
/// three other classes.
const A: u64 = X;
const A2: u64 = X + 0x1_0000;
const B: u64 = X + 0x80;
const C: u64 = X + 0x100;
const S: u64 = X + 0x2_0000;
const T: u64 = X + 0x2_0800;

/// The handoff's words: the main thread's count and the sibling's.
const GO: u64 = X + 0x1000;
const FLAG: u64 = X + 0x1080;

/// The value the stores write.
const V: u64 = 0x5354_4F52;

const SYNC: u32 = 0x7C00_04AC;

/// The sibling's modes in the probe's order.
const NONE: usize = 0;
const SAME: usize = 1;
const OTHER: usize = 2;

/// The main thread's store sets in the probe's order, as registers.
const SETS: [&[u32]; 7] = [
    &[8],
    &[8, 5],
    &[5],
    &[7, 8],
    &[7, 8, 5],
    &[8, 6],
    &[7, 8, 6],
];
const SET_A: usize = 0;
const SET_AC: usize = 1;
const SET_A2A: usize = 3;
const SET_A2AC: usize = 4;
const SET_AB: usize = 5;
const SET_A2AB: usize = 6;

/// The registers of the lines.
const LINE_REGS: [(usize, u64); 6] = [(8, A), (7, A2), (6, B), (5, C), (10, S), (11, T)];

/// The console's payload as big-endian words.
fn console_words() -> Vec<u64> {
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
    assert_eq!(w[WORDS - 2], 1, "every stored word held");
    assert_eq!(w[WORDS - 3], 8, "eight runs a loop");
    assert_eq!(w[67], 0, "no handoff ran out");
    assert_eq!(w[66], 1, "the sibling reported it ran");
    w
}

/// The console's cycles an iteration of the fastest run of store set `m`
/// beside sibling mode `s`.
fn console(w: &[u64], s: usize, m: usize) -> f64 {
    (w[2 * (7 * s + m)] * PPU_CYCLES_PER_TB_TICK) as f64 / ITER
}

/// The `bdnz` that branches back over `n` words.
fn bdnz_back(n: usize) -> u32 {
    0x4200_0000 | ((-4 * n as i32) as u32 & 0xFFFC)
}

/// The main thread's loop of store set `m`: `dcbf` of every line, a
/// `sync`, the next count to GO, a spin until FLAG holds it, the stores
/// and a `sync`.
fn main_words(m: usize) -> Vec<u32> {
    let mut words: Vec<u32> = LINE_REGS
        .iter()
        .map(|&(r, _)| 0x7C00_00AC | ((r as u32) << 11))
        .collect();
    words.extend([
        SYNC,
        // `addi r20,r20,1`, `stw r20,0(r27)`.
        0x3A94_0001,
        0x929B_0000,
        // `lwz r21,0(r28)`, `cmpw r21,r20`, `bne` back to the `lwz`.
        0x82BC_0000,
        0x7C15_A000,
        0x4082_FFF8,
    ]);
    // `stw r4,0(rN)`.
    words.extend(SETS[m].iter().map(|&r| 0x9080_0000 | (r << 16)));
    words.push(SYNC);
    words.push(bdnz_back(words.len()));
    words
}

/// The replay of store set `m`.
fn main_replay(m: usize) -> Replay {
    let mut seeds: Vec<Seed> = LINE_REGS.iter().map(|&(r, l)| Seed::Gpr(r, l)).collect();
    seeds.extend([
        Seed::Gpr(4, V),
        Seed::Gpr(27, GO),
        Seed::Gpr(28, FLAG),
        // A ring past the written lines gives the replay the memory.
        Seed::Ring(30, 0x3_0000, 0x1000, false),
    ]);
    Replay {
        loop_index: m,
        words: Box::leak(main_words(m).into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// The sibling of mode `s`: a spin until GO changes, a store to its line
/// when it has one, then the count to FLAG.
///
/// Each PPU unit of a replay keeps its own caches, so the main thread's
/// `dcbf` leaves the sibling's line in the sibling's L2. The sibling
/// flushes its line with `dcbf` and a `sync` before its store, so the
/// store misses as on the console. The flush runs before the store, so
/// the store still starts at the same point before the main thread's
/// stores.
fn sibling(s: usize) -> Sibling {
    let line = [None, Some(S), Some(T)][s];
    let mut words = vec![
        // `lwz r21,0(r27)`, `cmpw r21,r22`, `beq` back to the `lwz`,
        // `mr r22,r21`.
        0x82BB_0000,
        0x7C15_B000,
        0x4182_FFF8,
        0x7EB6_AB78,
    ];
    if line.is_some() {
        // `dcbf 0,r9`, `sync`, `stw r6,0(r9)`.
        words.extend([0x7C00_48AC, SYNC, 0x90C9_0000]);
    }
    // `stw r21,0(r28)`.
    words.push(0x92BC_0000);
    words.push(bdnz_back(words.len()));
    let seeds = vec![
        Seed::Gpr(9, line.unwrap_or(0)),
        Seed::Gpr(6, V),
        Seed::Gpr(27, GO),
        Seed::Gpr(28, FLAG),
    ];
    Sibling {
        words: Box::leak(words.into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// Iterations each replay times, after as many that warm it.
const REPLAYED: u64 = 8;

/// CellGov's cycles an iteration of store set `m` beside sibling mode `s`.
fn cellgov(s: usize, m: usize) -> f64 {
    replay_beside_for(&main_replay(m), 1, &sibling(s), REPLAYED)
        .unwrap_or_else(|| panic!("mode {s} set {m} faults"))
}

/// The cycles store set `with` takes over store set `base` beside sibling
/// mode `s`, on the console and in CellGov.
fn steps(w: &[u64], s: usize, base: usize, with: usize) -> (f64, f64) {
    (
        console(w, s, with) - console(w, s, base),
        cellgov(s, with) - cellgov(s, base),
    )
}

#[test]
fn a_store_miss_behind_a_class_wait_for_the_siblings_store_adds_less_than_half_a_class_window() {
    let w = console_words();
    // The main thread's A waits for the sibling's store in its class: it
    // takes longer beside that store than beside one in another class.
    let (console_wait, model_wait) = (
        console(&w, SAME, SET_A) - console(&w, OTHER, SET_A),
        cellgov(SAME, SET_A) - cellgov(OTHER, SET_A),
    );
    assert!(
        console_wait > TELL && model_wait > TELL,
        "A waits {console_wait:.0} cycles for the sibling's store on the console, \
         {model_wait:.0} in CellGov"
    );
    for with in [SET_AC, SET_AB] {
        let (console_step, model_step) = steps(&w, SAME, SET_A, with);
        assert!(
            console_step < TELL && model_step < TELL,
            "set {with}: the store behind A adds {console_step:.0} cycles on the console, \
             {model_step:.0} in CellGov"
        );
    }
}

#[test]
fn a_store_miss_behind_a_class_wait_for_the_threads_own_store_adds_less_than_half_a_class_window() {
    let w = console_words();
    for with in [SET_A2AC, SET_A2AB] {
        let (console_step, model_step) = steps(&w, NONE, SET_A2A, with);
        assert!(
            console_step < TELL && model_step < TELL,
            "set {with}: the store behind A' and A adds {console_step:.0} cycles on the \
             console, {model_step:.0} in CellGov"
        );
    }
}
