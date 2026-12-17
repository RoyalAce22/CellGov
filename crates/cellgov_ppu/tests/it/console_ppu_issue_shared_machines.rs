//! CellGov's PPU timing against the `ppu_issue_shared_machines` and
//! `ppu_issue_shared_kinds` console captures: what a sibling PPE thread's
//! work at the L2 costs the other thread's stores.
//!
//! The probes time four loops on the main thread. Each loop flushes up to
//! six lines with `dcbf` and a `sync`, stores a word to each, runs one
//! barrier and 256 dependent `addi`:
//! - loop 0: no store, a `sync`;
//! - loop 1: one store, a `sync`;
//! - loop 2: six stores, a `sync`;
//! - loop 3: six stores, an `lwsync`.
//!
//! Each loop runs alone and beside a sibling thread that runs one kind of
//! work, over and over. The sibling's six stores flush and miss their
//! lines, so its fetches keep read-and-claim machines of the L2 that the
//! main thread's misses wait for.
//!
//! The model gives the main thread's misses the machines the sibling's
//! tasks leave. It falls well short of the console's cost, and it has no
//! wait of a `sync` for a sibling's tasks. Tests pin those differences.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, replay_measured_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::{
    PPU_CYCLES_PER_TB_TICK, PPU_STORE_MISS_FETCH_CYCLES, PPU_STORE_MISS_RC_FULL_CYCLES,
};

/// The probes whose captures this file replays.
const MACHINES: &str = "ppu_issue_shared_machines";
const KINDS: &str = "ppu_issue_shared_kinds";

/// The payload's words of each probe, and the word each ends with when the
/// probe wrote every word.
const MACHINES_WORDS: usize = 92;
const KINDS_WORDS: usize = 158;
const MACHINES_DONE: u64 = 0x5053_4d53;
const KINDS_DONE: u64 = 0x5053_534b;

/// The main thread's loops a phase times, and their iterations.
const LOOPS: usize = 4;
const ITER: f64 = 64.0;

/// The dependent `addi` after the barrier.
const CHAIN: usize = 256;

/// The first line the main thread stores to, in the replay's memory, and
/// where the sibling's lines are past it.
const X: u64 = 0x8000;
const SAME_OFFSET: u64 = 0x1_0000;
const OTHER_OFFSET: u64 = 0x2_0000 + 8 * 128;

/// The value the stores write.
const V: u64 = 0x5354_4F52;

const SYNC: u32 = 0x7C00_04AC;
const LWSYNC: u32 = 0x7C20_04AC;

/// Iterations each replay times, after as many that warm it.
const REPLAYED: u64 = 8;

/// The kinds probe's phases.
const KINDS_NONE: usize = 0;
const KINDS_ADDI: usize = 1;
const KINDS_FLUSH_SYNC: usize = 4;
const KINDS_FLUSH_SYNC_STORES: usize = 6;
const KINDS_FLUSH_STORES: usize = 5;

/// The machines probe's phases.
const MACHINES_ADDI: usize = 1;
const MACHINES_OTHER: usize = 2;
const MACHINES_SAME: usize = 3;

/// The loop that does six stores and a `sync`, and the one with an
/// `lwsync`.
const SIX_SYNC: usize = 2;
const SIX_LWSYNC: usize = 3;

/// The console's payload of `probe` as big-endian words. The `phases`
/// words from `reported` hold 1 for each phase whose sibling reported it
/// ran, and 0 for phase 0, which runs none.
fn console_words(probe: &str, words: usize, done: u64, reported: usize, phases: usize) -> Vec<u64> {
    let path = cellgov_micro_suite::required_capture!(probe, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 8 * words);
    let w: Vec<u64> = p
        .chunks_exact(8)
        .map(|w| u64::from_be_bytes(w.try_into().expect("8 bytes")))
        .collect();
    assert_eq!(w[words - 1], done, "{probe}: the probe wrote every word");
    assert_eq!(w[words - 3], 8, "{probe}: eight runs a loop");
    assert_eq!(w[reported], 0, "{probe}: phase 0 runs no sibling");
    for phase in 1..phases {
        assert_eq!(
            w[reported + phase],
            1,
            "{probe}: the sibling of phase {phase} reported it ran"
        );
    }
    w
}

/// The kinds probe's payload, and the machines probe's.
fn kinds() -> Vec<u64> {
    console_words(KINDS, KINDS_WORDS, KINDS_DONE, 147, 7)
}

fn machines() -> Vec<u64> {
    console_words(MACHINES, MACHINES_WORDS, MACHINES_DONE, 84, 4)
}

/// Loop `LOOPS * phase + l`'s cycles an iteration in its fastest run, on
/// the console.
fn fastest(w: &[u64], phase: usize, l: usize) -> f64 {
    (w[2 * (LOOPS * phase + l)] * PPU_CYCLES_PER_TB_TICK) as f64 / ITER
}

/// The loop of `stores` stores and `barrier` as the probes build it, from
/// its aligned label through the `bdnz`.
fn main_words(stores: usize, barrier: u32) -> Vec<u32> {
    // `mr r6,r3`, then `dcbf 0,r6` and `addi r6,r6,128` for each line.
    let mut words = vec![0x7C66_1B78];
    for _ in 0..stores {
        words.extend([0x7C00_30AC, 0x38C6_0080]);
    }
    words.push(SYNC);
    // `stw r10,128 * i(r3)`.
    words.extend((0..stores as u32).map(|i| 0x9143_0000 | (128 * i)));
    words.push(barrier);
    words.extend(std::iter::repeat_n(0x3929_0001u32, CHAIN));
    words.push(bdnz_back(words.len()));
    words
}

/// The `bdnz` that branches back over `n` words.
fn bdnz_back(n: usize) -> u32 {
    0x4200_0000 | ((-4 * n as i32) as u32 & 0xFFFC)
}

/// The replay of loop `l`.
fn main_replay(l: usize) -> Replay {
    let (stores, barrier) = [(0, SYNC), (1, SYNC), (6, SYNC), (6, LWSYNC)][l];
    let seeds = vec![
        Seed::Gpr(3, X),
        Seed::Gpr(10, V),
        // A ring past the written lines gives the replay the memory.
        Seed::Ring(30, 0x4_0000, 0x1000, false),
    ];
    Replay {
        loop_index: l,
        words: Box::leak(main_words(stores, barrier).into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// The sibling's pass: from `r9`, six `dcbf` and `addi`, a `sync` when
/// `sync`, and six `stw r6`.
fn flushing_sibling(offset: u64, sync: bool) -> Sibling {
    // `mr r12,r9`, then `dcbf 0,r12` and `addi r12,r12,128`.
    let mut words = vec![0x7D2C_4B78];
    for _ in 0..6 {
        words.extend([0x7C00_60AC, 0x398C_0080]);
    }
    if sync {
        words.push(SYNC);
    }
    // `stw r6,128 * i(r9)`.
    words.extend((0..6u32).map(|i| 0x90C9_0000 | (128 * i)));
    words.push(bdnz_back(words.len()));
    let seeds = vec![Seed::Gpr(9, X + offset), Seed::Gpr(6, V)];
    Sibling {
        words: Box::leak(words.into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// The sibling of independent `addi`: four of them and a `bdnz`.
const ADDI: Sibling = Sibling {
    words: &[
        0x3A31_0001,
        0x3A52_0001,
        0x3A73_0001,
        0x3A94_0001,
        0x4200_FFF0,
    ],
    seeds: &[],
};

/// The sibling of the kinds probe's phase 4: six `dcbf` and a `sync`.
fn flush_only_sibling() -> Sibling {
    // `mr r12,r9`, then `dcbf 0,r12` and `addi r12,r12,128`.
    let mut words = vec![0x7D2C_4B78];
    for _ in 0..6 {
        words.extend([0x7C00_60AC, 0x398C_0080]);
    }
    words.push(SYNC);
    words.push(bdnz_back(words.len()));
    let seeds = vec![Seed::Gpr(9, X + OTHER_OFFSET)];
    Sibling {
        words: Box::leak(words.into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// Loop `l`'s cycles an iteration in CellGov beside `sibling`, or alone.
fn cellgov(l: usize, sibling: Option<&Sibling>) -> f64 {
    let alone = Sibling {
        words: &[],
        seeds: &[],
    };
    let beside = usize::from(sibling.is_some());
    replay_beside_for(&main_replay(l), beside, sibling.unwrap_or(&alone), REPLAYED)
        .unwrap_or_else(|| panic!("loop {l} faults"))
}

/// The largest share of the console's cycles that the model may differ by
/// for a loop alone.
const BAND: f64 = 0.20;

#[test]
fn each_loop_alone_replays_within_the_band_of_the_console() {
    let w = kinds();
    assert_loops_within_band(
        0..LOOPS,
        BAND,
        |l| cellgov(l, None),
        |l| fastest(&w, KINDS_NONE, l),
    );
}

/// The least that a loop's fastest run on the console grows when its
/// sibling runs `dcbf` and a `sync`, against the same loop beside a
/// sibling of `addi`.
const CONSOLE_GROWTH: f64 = 2.0;

/// The model slows the `sync` loop too, by far less than the console does.
/// `the_model_falls_short_of_the_console_beside_a_sibling_that_misses_the_l2`
/// pins that difference.
#[test]
fn a_sibling_that_flushes_lines_slows_the_console_s_two_barrier_loops_and_the_model_s_sync_loop() {
    let w = kinds();
    for l in [SIX_SYNC, SIX_LWSYNC] {
        let (console_addi, console_flush) =
            (fastest(&w, KINDS_ADDI, l), fastest(&w, KINDS_FLUSH_SYNC, l));
        assert!(
            console_flush > CONSOLE_GROWTH * console_addi,
            "loop {l}: the console beside the flushing sibling {console_flush:.0} cycles, \
             beside addi {console_addi:.0}"
        );
    }
    let (addi, flushing) = (
        cellgov(SIX_SYNC, Some(&ADDI)),
        cellgov(SIX_SYNC, Some(&flush_only_sibling())),
    );
    assert!(
        flushing > addi,
        "six stores and a sync: beside the flushing sibling {flushing:.0} cycles, \
         beside addi {addi:.0}"
    );
}

/// How many times the console's cycles an iteration may exceed the
/// model's, for a loop the model does not reproduce.
const MODEL_SHORT_BY: f64 = 2.0;

#[test]
fn the_model_falls_short_of_the_console_beside_a_sibling_that_misses_the_l2() {
    let w = kinds();
    let rows = [
        (KINDS_FLUSH_SYNC, SIX_SYNC, flush_only_sibling()),
        (KINDS_FLUSH_SYNC, SIX_LWSYNC, flush_only_sibling()),
        (
            KINDS_FLUSH_SYNC_STORES,
            1,
            flushing_sibling(OTHER_OFFSET, true),
        ),
        (
            KINDS_FLUSH_SYNC_STORES,
            SIX_SYNC,
            flushing_sibling(OTHER_OFFSET, true),
        ),
    ];
    for (phase, l, sibling) in &rows {
        let (console, model) = (fastest(&w, *phase, *l), cellgov(*l, Some(sibling)));
        // The model's known difference: its sibling's tasks hold the
        // machines for fewer cycles than the console's sibling does. This
        // assertion goes red once the model reproduces the console's cost;
        // assert the two within a band then.
        assert!(
            console > MODEL_SHORT_BY * model,
            "phase {phase} loop {l}: the model now reaches the console \
             (CellGov {model:.0} cycles an iteration, the console {console:.0}); \
             assert the two within a band instead"
        );
    }
}

/// The least that a bare `sync` on the console takes beside a sibling that
/// stores to lines the L2 does not hold, as a multiple of its time beside
/// a sibling of `addi`.
const SYNC_GROWTH: f64 = 2.5;

#[test]
fn a_sync_waits_for_a_siblings_store_misses_on_the_console_though_the_model_waits_for_none() {
    let w = kinds();
    // The sibling of phase 5 issues no `sync` of its own: a bare `sync` of
    // the main thread slows only for the sibling's fetches.
    let (addi, stores) = (
        fastest(&w, KINDS_ADDI, 0),
        fastest(&w, KINDS_FLUSH_STORES, 0),
    );
    assert!(
        stores > SYNC_GROWTH * addi,
        "a bare sync: beside the sibling's store misses {stores:.0} cycles an iteration, \
         beside addi {addi:.0}"
    );
    // The model's `sync` waits for no task of the sibling, so the loop
    // keeps its time beside `addi`. This assertion goes red once the
    // model's `sync` waits for the sibling.
    let sibling = flushing_sibling(OTHER_OFFSET, false);
    let (m_addi, m_stores) = (cellgov(0, Some(&ADDI)), cellgov(0, Some(&sibling)));
    assert!(
        m_stores <= m_addi * (1.0 + BAND),
        "a bare sync: beside the sibling's store misses {m_stores:.0} cycles an \
         iteration in CellGov, beside addi {m_addi:.0}; assert it against the console"
    );
}

#[test]
fn a_store_miss_waits_at_most_two_tasks_in_the_model_beside_a_sibling_that_flushes_and_stores_with_no_sync(
) {
    // The model passes the main thread no more than one task's length of
    // each machine, so the main thread's one store miss waits at most that
    // long.
    let sibling = flushing_sibling(OTHER_OFFSET, false);
    let (m_addi, m_stores) = (cellgov(1, Some(&ADDI)), cellgov(1, Some(&sibling)));
    let task = (PPU_STORE_MISS_FETCH_CYCLES + PPU_STORE_MISS_RC_FULL_CYCLES) as f64;
    assert!(
        m_stores <= m_addi + 2.0 * task,
        "one store miss and a sync: beside the sibling's store misses {m_stores:.0} \
         cycles an iteration in CellGov, beside addi {m_addi:.0}"
    );
}

/// Six store misses and a barrier beside the phase 5 sibling. That
/// sibling's stores and flushes wait for a free machine, so its tasks keep
/// the machines busy at their pace. The model's loops stay under the
/// console's: its sibling does not hold the machines as long.
#[test]
fn six_store_misses_slow_beside_a_sibling_that_flushes_and_stores_with_no_sync_and_stay_under_the_console(
) {
    let w = kinds();
    let sibling = flushing_sibling(OTHER_OFFSET, false);
    for l in [SIX_SYNC, SIX_LWSYNC] {
        let console = fastest(&w, KINDS_FLUSH_STORES, l);
        let (addi, stores) = (cellgov(l, Some(&ADDI)), cellgov(l, Some(&sibling)));
        assert!(
            addi < stores && stores < console,
            "loop {l}: beside the sibling's store misses {stores:.0} cycles an iteration in \
             CellGov, beside addi {addi:.0}, the console {console:.0}"
        );
    }
}

/// How many times the console's cycles a pass may exceed the model's, for
/// the phase 5 sibling's loop alone. The model's pass is a third short.
const PASS_SHORT_BY: f64 = 1.2;

/// The phase 5 sibling's own loop, six `dcbf`, six `stw` and a `bdnz` with no
/// `sync`, run as the replayed loop alone.
fn flushing_sibling_alone() -> Replay {
    let sibling = flushing_sibling(OTHER_OFFSET, false);
    let seeds = vec![
        Seed::Gpr(9, X + OTHER_OFFSET),
        Seed::Gpr(6, V),
        Seed::Ring(30, 0x4_0000, 0x1000, false),
    ];
    Replay {
        loop_index: 0,
        words: sibling.words,
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// The console's cycles a pass of the phase 5 sibling's loop takes while
/// the main thread sleeps. A round is four passes.
fn console_flushing_pass(w: &[u64]) -> f64 {
    let (rounds, ticks) = (
        w[112 + 2 * KINDS_FLUSH_STORES],
        w[113 + 2 * KINDS_FLUSH_STORES],
    );
    (ticks * PPU_CYCLES_PER_TB_TICK) as f64 / rounds as f64 / 4.0
}

#[test]
fn a_thread_that_flushes_and_stores_with_no_sync_runs_at_the_machines_pace_and_the_model_runs_its_pass_faster_than_the_console(
) {
    let w = kinds();
    let alone = Sibling {
        words: &[],
        seeds: &[],
    };
    let model = replay_measured_for(&flushing_sibling_alone(), 0, &alone, 128)
        .expect("the sibling's loop replays alone")
        .cycles;
    let console = console_flushing_pass(&w);
    // The thread's tasks wait for the six machines: no pass takes less than
    // a task of each kind, whatever the thread's clock does.
    let task = (PPU_STORE_MISS_FETCH_CYCLES + PPU_STORE_MISS_RC_FULL_CYCLES) as f64;
    assert!(
        model > task,
        "a pass of six flushes and six stores takes {model:.0} cycles in CellGov, \
         under one task of {task:.0}"
    );
    // The model's known difference: its machines work a pass faster than
    // the console's do. This assertion goes red once the model's pass
    // reaches the console's; assert the two within the spread then.
    assert!(
        console > PASS_SHORT_BY * model,
        "the model's pass now reaches the console's (CellGov {model:.0} cycles, the \
         console {console:.0}); assert the two within the spread instead"
    );
}

#[test]
fn a_sibling_of_six_store_misses_slows_six_store_misses_on_the_console_and_most_when_the_classes_differ(
) {
    let w = machines();
    let (addi, other, same) = (
        fastest(&w, MACHINES_ADDI, SIX_SYNC),
        fastest(&w, MACHINES_OTHER, SIX_SYNC),
        fastest(&w, MACHINES_SAME, SIX_SYNC),
    );
    assert!(same > 1.5 * addi, "same classes {same:.0}, addi {addi:.0}");
    assert!(
        other > same,
        "other classes {other:.0}, same classes {same:.0}"
    );
    let (m_addi, m_other, m_same) = (
        cellgov(SIX_SYNC, Some(&ADDI)),
        cellgov(SIX_SYNC, Some(&flushing_sibling(OTHER_OFFSET, true))),
        cellgov(SIX_SYNC, Some(&flushing_sibling(SAME_OFFSET, true))),
    );
    assert!(
        m_same > m_addi && m_other > m_addi,
        "same classes {m_same:.0}, other classes {m_other:.0}, addi {m_addi:.0}"
    );
    // The model's known difference: it orders the sibling's two placements
    // the other way. Each `dcbf` of the sibling waits for the `addi` that
    // forms its address, which spaces the sibling's flushes. This
    // assertion goes red once the model orders the placements as the
    // console does; assert `m_other > m_same` then.
    assert!(
        m_same > m_other,
        "the model now orders the placements as the console does (other classes \
         {m_other:.0}, same classes {m_same:.0}); assert other above same instead"
    );
}
