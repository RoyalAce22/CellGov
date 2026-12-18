//! CellGov's PPU timing against the `ppu_issue_miss_sibling` console
//! capture: whether a sibling PPE thread slows the other thread's L2
//! misses by the read-and-claim machines its own misses keep, or by its
//! own barriers.
//!
//! The probe times six loops on the main thread:
//! - loop 0: 256 dependent `addi`;
//! - loop 1: a `sync`, then the `addi`;
//! - loop 2: six `dcbf`, a `sync`, then the `addi`;
//! - loop 3: six `dcbf`, a `sync`, six `stw`, a `sync`, then the `addi`;
//! - loop 4: loop 3 with an `lwsync` in place of the second `sync`;
//! - loop 5: six `dcbf` and six `stw`, with no barrier.
//!
//! Each loop runs alone and beside a sibling thread that runs one kind of
//! work, over and over. The `dcbf` and `stw` miss the L2.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_measured_for, Measured, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_miss_sibling";

/// The payload's words, and the word it ends with when the probe wrote
/// every word.
const WORDS: usize = 274;
const DONE: u64 = 0x504d_5342;

/// The probe's phases, and the main thread's loops in each.
const PHASES: usize = 9;
const LOOPS: usize = 6;

/// The runs of each loop, and the iterations of each run.
const REPS: u64 = 9;
const ITER: f64 = 64.0;

/// The thread exit value each sibling passes.
const SIBLING_EXIT: u64 = 0x5157;

/// Where the payload's per-loop and per-phase words start.
const W_ROUNDS: usize = 108;
const W_TICKS: usize = 162;
const W_ALONE: usize = 216;
const W_CREATE: usize = 234;
const W_JOIN: usize = 243;
const W_EXIT: usize = 252;
const W_STARTED: usize = 261;

const SYNC: u32 = 0x7C00_04AC;
const LWSYNC: u32 = 0x7C20_04AC;
/// `addi r9,r9,1`.
const ADDI_R9: u32 = 0x3929_0001;
/// `addi r11,r11,1`.
const ADDI_R11: u32 = 0x396B_0001;

/// The first line the main thread stores to in the replay's memory, where
/// the sibling's lines are past it, and the value the stores write.
const X: u64 = 0x8000;
const OTHER_OFFSET: u64 = 0x2_0000 + 8 * 128;
const V: u64 = 0x5354_4F52;

/// Iterations each replay times, after as many that warm it.
const REPLAYED: u64 = 8;

/// The phases.
const ALONE: usize = 0;
const ADDI: usize = 1;
const FLUSH_SYNC: usize = 2;
const FLUSH_SPACED: usize = 3;
const SYNC_SPACED: usize = 4;
const FLUSH_SYNC_SPACED: usize = 5;
const FLUSH_SYNC_STORES: usize = 6;
const FLUSH_STORES_SPACED: usize = 7;
const FLUSH_STORES: usize = 8;

/// The loops.
const CHAIN_LOOP: usize = 0;
const SYNC_LOOP: usize = 1;
const FLUSH_LOOP: usize = 2;
const STORE_LOOP: usize = 3;
const STORE_LWSYNC_LOOP: usize = 4;
const NO_BARRIER_LOOP: usize = 5;

/// The console's payload as big-endian words.
fn console() -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * WORDS);
    let w: Vec<u64> = p
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(w[WORDS - 1], DONE, "the probe wrote every word");
    assert_eq!(w[WORDS - 3], REPS, "nine runs a loop");
    assert_eq!(w[WORDS - 2], 1, "every stored word holds its value");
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

/// Loop `l`'s cycles an iteration in its fastest run beside the sibling of
/// `phase`, on the console.
fn fastest(w: &[u64], phase: usize, l: usize) -> f64 {
    (w[2 * (LOOPS * phase + l)] * PPU_CYCLES_PER_TB_TICK) as f64 / ITER
}

/// The sibling's rounds while loop `l` ran beside it, on the console.
fn sibling_rounds(w: &[u64], phase: usize, l: usize) -> u64 {
    w[W_ROUNDS + LOOPS * phase + l]
}

/// The `bdnz` that branches back over `n` words.
fn bdnz_back(n: usize) -> u32 {
    0x4200_0000 | ((-4 * n as i32) as u32 & 0xFFFC)
}

/// From the line in `base`, six `dcbf` through `scratch`.
fn flush6(scratch: u32, base: u32) -> Vec<u32> {
    // `mr scratch,base`, then `dcbf 0,scratch` and `addi scratch,scratch,128`.
    let mut words = vec![0x7C00_0378 | (base << 21) | (scratch << 16) | (base << 11)];
    for _ in 0..6 {
        words.extend([
            0x7C00_00AC | (scratch << 11),
            0x3800_0080 | (scratch << 21) | (scratch << 16),
        ]);
    }
    words
}

/// Six `stw value,128 * i(base)`.
fn stw6(value: u32, base: u32) -> impl Iterator<Item = u32> {
    (0..6u32).map(move |i| 0x9000_0000 | (value << 21) | (base << 16) | (128 * i))
}

/// The replay of loop `l`, as the probe builds it.
fn main_replay(l: usize) -> Replay {
    let mut words = Vec::new();
    if l >= FLUSH_LOOP {
        words.extend(flush6(6, 3));
    }
    match l {
        SYNC_LOOP | FLUSH_LOOP => words.push(SYNC),
        STORE_LOOP | STORE_LWSYNC_LOOP => {
            words.push(SYNC);
            words.extend(stw6(10, 3));
            words.push(if l == STORE_LOOP { SYNC } else { LWSYNC });
        }
        NO_BARRIER_LOOP => words.extend(stw6(10, 3)),
        _ => {}
    }
    if l != NO_BARRIER_LOOP {
        words.extend(std::iter::repeat_n(ADDI_R9, 256));
    }
    words.push(bdnz_back(words.len()));
    let seeds = vec![
        Seed::Gpr(3, X),
        Seed::Gpr(10, V),
        // A ring past the written lines gives the replay the memory.
        Seed::Ring(30, 0x4_0000, 0x1000, false),
    ];
    Replay {
        loop_index: l,
        words: Box::leak(words.into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// The sibling's pass of `phase`, as the probe builds it.
fn sibling(phase: usize) -> Sibling {
    let mut words = Vec::new();
    let flushes = !matches!(phase, ADDI | SYNC_SPACED);
    if flushes {
        words.extend(flush6(12, 9));
    }
    match phase {
        // The probe's pass is its four independent `addi` on r17 to r20,
        // written twice.
        ADDI => words.extend([0x3A31_0001, 0x3A52_0001, 0x3A73_0001, 0x3A94_0001].repeat(2)),
        FLUSH_SYNC | SYNC_SPACED | FLUSH_SYNC_SPACED => words.push(SYNC),
        FLUSH_SYNC_STORES => {
            words.push(SYNC);
            words.extend(stw6(6, 9));
        }
        FLUSH_STORES_SPACED | FLUSH_STORES => words.extend(stw6(6, 9)),
        _ => {}
    }
    if matches!(
        phase,
        FLUSH_SPACED | SYNC_SPACED | FLUSH_SYNC_SPACED | FLUSH_STORES_SPACED
    ) {
        words.extend(std::iter::repeat_n(ADDI_R11, 256));
    }
    words.push(bdnz_back(words.len()));
    Sibling {
        words: Box::leak(words.into_boxed_slice()),
        seeds: Box::leak(vec![Seed::Gpr(9, X + OTHER_OFFSET), Seed::Gpr(6, V)].into_boxed_slice()),
    }
}

/// Loop `l` in CellGov beside the sibling of `phase`, or alone for phase
/// 0.
fn cellgov(l: usize, phase: usize) -> Measured {
    let beside = usize::from(phase != ALONE);
    let s = sibling(phase.max(ADDI));
    replay_measured_for(&main_replay(l), beside, &s, REPLAYED)
        .unwrap_or_else(|| panic!("loop {l} beside phase {phase} faults"))
}

/// The share of the console's fastest run that the model may differ by
/// for a loop alone.
const ALONE_BAND: f64 = 0.06;

/// Loop 5 is not a row: the model runs six `dcbf` and six `stw` with no
/// barrier faster than the console does, a difference that
/// `console_ppu_issue_shared_machines` already pins.
#[test]
fn each_loop_but_the_one_with_no_barrier_replays_alone_within_the_band_of_the_console() {
    let w = console();
    assert_loops_within_band(
        CHAIN_LOOP..NO_BARRIER_LOOP,
        ALONE_BAND,
        |l| cellgov(l, ALONE).cycles,
        |l| fastest(&w, ALONE, l),
    );
}

/// The cycles an iteration by which the sibling of `phase` slows loop
/// `l`, against the sibling of `addi`.
fn excess(loop_cycles: impl Fn(usize, usize) -> f64, phase: usize, l: usize) -> f64 {
    loop_cycles(phase, l) - loop_cycles(ADDI, l)
}

/// What a sibling adds to the six store misses of loop 3 beyond what it
/// adds to the bare `sync` of loop 1.
fn store_residue(loop_cycles: impl Fn(usize, usize) -> f64, phase: usize) -> f64 {
    excess(&loop_cycles, phase, STORE_LOOP) - excess(&loop_cycles, phase, SYNC_LOOP)
}

/// The largest share of loop 3's excess that its store misses may add
/// beyond the bare `sync`'s excess, on the console.
const STORE_SHARE: f64 = 0.15;

/// The share of loop 3 beside `addi` on the console by which the model's
/// store residue may differ from the console's.
const RESIDUE_BAND: f64 = 0.10;

/// How many times the console's bare `sync` loop may exceed the model's
/// beside these siblings.
const SYNC_SHORT_BY: f64 = 2.0;

/// Two siblings double loop 3 on the console: one of six `dcbf` and a
/// `sync`, and one of six `dcbf` and six `stw` with no `sync`. Each slows
/// loop 1, which has no load or store, by about as much. So the
/// read-and-claim machines that the sibling's misses keep explain little
/// of the wait. The model's store misses add what the console's add.
#[test]
fn a_sibling_slows_six_store_misses_and_a_sync_about_as_much_as_a_bare_sync() {
    let w = console();
    let console = |phase, l| fastest(&w, phase, l);
    let model = |phase, l| cellgov(l, phase).cycles;
    let c_addi = console(ADDI, STORE_LOOP);
    for phase in [FLUSH_SYNC, FLUSH_STORES] {
        let c_excess = excess(console, phase, STORE_LOOP);
        let (c, m) = (store_residue(console, phase), store_residue(model, phase));
        assert!(
            c_excess > c_addi && c.abs() <= STORE_SHARE * c_excess,
            "phase {phase}: the sibling slows loop 3 on the console by {c_excess:.0} cycles \
             of {c_addi:.0}, and its store misses add {c:.0} to the bare sync's excess"
        );
        assert!(
            (m - c).abs() <= RESIDUE_BAND * c_addi,
            "phase {phase}: the store misses add {m:.0} cycles in CellGov, {c:.0} on the console"
        );
        // The model's `sync` waits for the sibling's tasks on the machines,
        // at most one task of each, but for neither the sibling's queued
        // requests nor its `sync`.
        let (c_sync, m_sync) = (console(phase, SYNC_LOOP), model(phase, SYNC_LOOP));
        assert!(
            c_sync > SYNC_SHORT_BY * m_sync,
            "phase {phase}: a bare sync loop takes CellGov {m_sync:.0} cycles, the console \
             {c_sync:.0}"
        );
    }
}

/// The share of loop 5's cycles beside `addi` by which a sibling of misses
/// may slow it on the console.
const KEEP_PACE: f64 = 0.05;

/// The largest share of its pace alone that a sibling keeps beside loop 5
/// on the console.
const STALLED_SHARE: f64 = 0.1;

/// The sibling's passes a cycle on the console while loop `l` ran, as a
/// share of its passes a cycle while the main thread slept.
fn sibling_share(w: &[u64], phase: usize, l: usize) -> f64 {
    let beside = sibling_rounds(w, phase, l) as f64 / w[W_TICKS + LOOPS * phase + l] as f64;
    let alone = w[W_ALONE + 2 * phase] as f64 / w[W_ALONE + 1 + 2 * phase] as f64;
    beside / alone
}

/// On the console, a thread that flushes and stores to missing lines with
/// no barrier keeps its pace beside a sibling of misses, and the sibling
/// all but stops. The model's sibling keeps most of its pace.
#[test]
fn a_thread_that_flushes_and_stores_with_no_barrier_stalls_a_sibling_of_misses_on_the_console() {
    let w = console();
    let c_addi = fastest(&w, ADDI, NO_BARRIER_LOOP);
    for phase in [FLUSH_SYNC_SPACED, FLUSH_STORES] {
        let c = fastest(&w, phase, NO_BARRIER_LOOP);
        let share = sibling_share(&w, phase, NO_BARRIER_LOOP);
        assert!(
            c <= (1.0 + KEEP_PACE) * c_addi && share < STALLED_SHARE,
            "phase {phase}: loop 5 takes the console {c:.0} cycles, {c_addi:.0} beside addi, \
             and its sibling keeps {share:.2} of its pace"
        );
        // The model's two threads share the L2 store queue and the machines
        // in turn, so its sibling keeps most of its pace.
        let (beside, own) = (
            cellgov(NO_BARRIER_LOOP, phase).sibling_cycles,
            cellgov(CHAIN_LOOP, phase).sibling_cycles,
        );
        let (beside, own) = (
            beside.expect("the sibling runs passes beside loop 5"),
            own.expect("the sibling runs passes beside loop 0"),
        );
        assert!(
            own / beside > STALLED_SHARE,
            "phase {phase}: beside loop 5 CellGov's sibling takes {beside:.0} cycles a pass, \
             {own:.0} beside loop 0"
        );
    }
}
