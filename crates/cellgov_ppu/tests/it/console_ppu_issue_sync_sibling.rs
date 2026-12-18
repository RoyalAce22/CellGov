//! CellGov's PPU timing against the `ppu_issue_sync_sibling` console
//! capture: what a sibling PPE thread's barriers and L2 misses cost the
//! other thread's barriers.
//!
//! The probe times five loops on the main thread. Each loop runs one
//! barrier, or none, and 256 dependent `addi`, and does no load or store:
//! - loop 0: no barrier;
//! - loop 1: a `sync`;
//! - loop 2: two `sync`;
//! - loop 3: an `lwsync`;
//! - loop 4: an `eieio`.
//!
//! Each loop runs alone and beside a sibling thread that runs one kind of
//! work, over and over. The main thread's waits are all for its sibling.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The probe whose capture this file replays.
const PROBE: &str = "ppu_issue_sync_sibling";

/// The payload's words, and the word it ends with when the probe wrote
/// every word.
const WORDS: usize = 238;
const DONE: u64 = 0x5053_5942;

/// The probe's phases, and the main thread's loops in each.
const PHASES: usize = 9;
const LOOPS: usize = 5;

/// The runs of each loop, and the iterations of each run.
const REPS: u64 = 9;
const ITER: f64 = 64.0;

/// The dependent `addi` after the barrier.
const CHAIN: usize = 256;

/// The thread exit value each sibling passes.
const SIBLING_EXIT: u64 = 0x5157;

const SYNC: u32 = 0x7C00_04AC;
const LWSYNC: u32 = 0x7C20_04AC;
const EIEIO: u32 = 0x7C00_06AC;
/// `addi r9,r9,1`.
const ADDI_R9: u32 = 0x3929_0001;
/// `addi r11,r11,1`.
const ADDI_R11: u32 = 0x396B_0001;

/// Where the sibling's lines start in the replay's memory, and the value
/// its stores write.
const SIBLING_LINES: u64 = 0x8000 + 0x2_0000 + 8 * 128;
const V: u64 = 0x5354_4F52;

/// Iterations each replay times, after as many that warm it.
const REPLAYED: u64 = 8;

/// The phases.
const ALONE: usize = 0;
const ADDI: usize = 1;
const SYNCS: usize = 2;
const LWSYNCS: usize = 3;
const SYNC_64: usize = 4;
const SYNC_256: usize = 5;
const FLUSH_STORES: usize = 6;
const FLUSHES: usize = 7;
const FLUSH_STORES_256: usize = 8;

/// The loops.
const NONE_LOOP: usize = 0;
const SYNC_LOOP: usize = 1;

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
    assert_eq!(w[235], REPS, "nine runs a loop");
    assert_eq!(w[236], 1, "every stored word holds its value");
    assert_eq!(w[225], 0, "phase 0 runs no sibling");
    for phase in 1..PHASES {
        assert_eq!(
            w[198 + phase],
            0,
            "the sibling of phase {phase} was created"
        );
        assert_eq!(w[207 + phase], 0, "the sibling of phase {phase} joined");
        assert_eq!(
            w[216 + phase],
            SIBLING_EXIT,
            "the sibling of phase {phase} exited"
        );
        assert_eq!(w[225 + phase], 1, "the sibling of phase {phase} ran");
    }
    w
}

/// Loop `l`'s cycles an iteration in its fastest run of `phase`, on the
/// console.
fn fastest(w: &[u64], phase: usize, l: usize) -> f64 {
    (w[2 * (LOOPS * phase + l)] * PPU_CYCLES_PER_TB_TICK) as f64 / ITER
}

/// The `bdnz` that branches back over `n` words.
fn bdnz_back(n: usize) -> u32 {
    0x4200_0000 | ((-4 * n as i32) as u32 & 0xFFFC)
}

/// The replay of loop `l`.
fn main_replay(l: usize) -> Replay {
    let mut words = match l {
        0 => vec![],
        1 => vec![SYNC],
        2 => vec![SYNC, SYNC],
        3 => vec![LWSYNC],
        _ => vec![EIEIO],
    };
    words.extend(std::iter::repeat_n(ADDI_R9, CHAIN));
    words.push(bdnz_back(words.len()));
    Replay {
        loop_index: l,
        words: Box::leak(words.into_boxed_slice()),
        // A ring past the sibling's lines gives the replay the memory.
        seeds: &[Seed::Ring(30, 0x4_0000, 0x1000, false)],
    }
}

/// The sibling's pass of `phase`, as the probe builds it.
fn sibling(phase: usize) -> Sibling {
    let mut words = Vec::new();
    let mut seeds = Vec::new();
    match phase {
        ADDI => words.extend([0x3A31_0001, 0x3A52_0001, 0x3A73_0001, 0x3A94_0001]),
        SYNCS => words.extend([SYNC; 4]),
        LWSYNCS => words.extend([LWSYNC; 4]),
        SYNC_64 | SYNC_256 => {
            let space = if phase == SYNC_64 { 64 } else { 256 };
            words.push(SYNC);
            words.extend(std::iter::repeat_n(ADDI_R11, space));
        }
        _ => {
            // `mr r12,r9`, then `dcbf 0,r12` and `addi r12,r12,128`.
            words.push(0x7D2C_4B78);
            for _ in 0..6 {
                words.extend([0x7C00_60AC, 0x398C_0080]);
            }
            if phase != FLUSHES {
                // `stw r6,128 * i(r9)`.
                words.extend((0..6u32).map(|i| 0x90C9_0000 | (128 * i)));
            }
            if phase == FLUSH_STORES_256 {
                words.extend(std::iter::repeat_n(ADDI_R11, 256));
            }
            seeds.extend([Seed::Gpr(9, SIBLING_LINES), Seed::Gpr(6, V)]);
        }
    }
    words.push(bdnz_back(words.len()));
    Sibling {
        words: Box::leak(words.into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// Loop `l`'s cycles an iteration in CellGov beside the sibling of
/// `phase`, or alone for phase 0.
fn cellgov(l: usize, phase: usize) -> f64 {
    let beside = usize::from(phase != ALONE);
    let s = sibling(phase.max(ADDI));
    replay_beside_for(&main_replay(l), beside, &s, REPLAYED)
        .unwrap_or_else(|| panic!("loop {l} beside phase {phase} faults"))
}

/// The share of the console's fastest run that the model may differ by
/// for a loop alone.
const ALONE_BAND: f64 = 0.06;

#[test]
fn each_loop_alone_replays_within_the_band_of_the_console() {
    let w = console();
    assert_loops_within_band(
        0..LOOPS,
        ALONE_BAND,
        |l| cellgov(l, ALONE),
        |l| fastest(&w, ALONE, l),
    );
}

/// The cycles an iteration that a `sync` adds to loop 0 beside the
/// sibling of `phase`.
fn sync_cost(loop_cycles: impl Fn(usize, usize) -> f64, phase: usize) -> f64 {
    loop_cycles(SYNC_LOOP, phase) - loop_cycles(NONE_LOOP, phase)
}

/// The share of a `sync`'s cost beside a sibling of `addi` by which its
/// cost beside a sibling's L2 misses must exceed it.
const MISS_GROWTH: f64 = 0.5;

/// A `sync` waits for the sibling's `dcbf` and store misses: on the
/// console, and in the model for at most one task of each machine.
#[test]
fn a_sync_waits_for_a_siblings_l2_misses_and_the_model_waits_less_than_the_console() {
    let w = console();
    let console = |l, phase| fastest(&w, phase, l);
    let model = |l, phase| cellgov(l, phase);
    let (c_addi, m_addi) = (sync_cost(console, ADDI), sync_cost(model, ADDI));
    let rows = [FLUSH_STORES, FLUSHES, FLUSH_STORES_256];
    for phase in rows {
        let (c, m) = (sync_cost(console, phase), sync_cost(model, phase));
        assert!(
            c > (1.0 + MISS_GROWTH) * c_addi && m > (1.0 + MISS_GROWTH) * m_addi,
            "phase {phase}: a sync costs the console {c:.0} cycles beside the sibling's \
             misses and {c_addi:.0} beside addi; CellGov {m:.0} and {m_addi:.0}"
        );
        // The model's known difference: it sees one task of each of the
        // sibling's machines, and not the requests that wait for them. This
        // assertion goes red once the model reaches the console; assert the
        // two within a band then.
        assert!(
            m < c,
            "phase {phase}: CellGov's sync now costs {m:.0} cycles, the console's {c:.0}"
        );
    }
}

/// The share of loop 0's time beside a sibling of `addi` by which a
/// sibling's barriers slow it on the console.
const BLOCK_GROWTH: f64 = 0.25;

/// The share of a `sync`'s cost alone that its cost beside a sibling's
/// barriers may differ by.
const OWN_SYNC_BAND: f64 = 0.15;

/// [CBE-Handbook p:320 s:10.7.2.10] a `sync` or an `lwsync` blocks both
/// threads until it completes.
///
/// So a sibling's barriers slow the main thread's `addi` with no barrier
/// of its own, and the main thread's own `sync` costs about what it costs
/// alone. The two threads' `sync` do not take turns.
#[test]
fn a_siblings_barriers_slow_the_whole_thread_on_the_console_and_not_in_the_model() {
    let w = console();
    let console = |l, phase| fastest(&w, phase, l);
    let c_addi = console(NONE_LOOP, ADDI);
    let m_addi = cellgov(NONE_LOOP, ADDI);
    let c_alone = sync_cost(console, ALONE);
    // Back-to-back `sync` (phase SYNCS) is no row. Its runs of loop 0 take
    // 612 to 33377 cycles an iteration: the block shows in the slow runs,
    // and the fastest falls under the time beside `addi`.
    let rows = [LWSYNCS, SYNC_64, SYNC_256];
    for phase in rows {
        let c = console(NONE_LOOP, phase);
        assert!(
            c > (1.0 + BLOCK_GROWTH) * c_addi,
            "phase {phase}: 256 addi take the console {c:.0} cycles, {c_addi:.0} beside addi"
        );
        // The model's known difference: a sibling's barrier puts no stall
        // on this thread. This assertion goes red once it does; assert the
        // loop within a band of the console then.
        let m = cellgov(NONE_LOOP, phase);
        assert!(
            m < (1.0 + BLOCK_GROWTH) * m_addi,
            "phase {phase}: 256 addi now take CellGov {m:.0} cycles, {m_addi:.0} beside addi"
        );
    }
    for phase in [SYNC_64, SYNC_256] {
        let c = sync_cost(console, phase);
        assert!(
            (c - c_alone).abs() <= OWN_SYNC_BAND * c_alone,
            "phase {phase}: a sync costs the console {c:.0} cycles, {c_alone:.0} alone"
        );
    }
}

/// The least that an `lwsync` costs the console beside a sibling of
/// store and flush misses, as a multiple of its cost beside `addi`.
const LWSYNC_GROWTH: f64 = 3.0;

/// The cycles an iteration that an `lwsync` adds to loop 0 beside the
/// sibling of `phase`.
fn lwsync_cost(loop_cycles: impl Fn(usize, usize) -> f64, phase: usize) -> f64 {
    loop_cycles(3, phase) - loop_cycles(NONE_LOOP, phase)
}

/// An `lwsync` waits for a sibling's `dcbf` misses on the console. The
/// model's `lwsync` waits for no task of the sibling.
#[test]
fn an_lwsync_waits_for_a_siblings_flush_misses_on_the_console_and_not_in_the_model() {
    let w = console();
    let console = |l, phase| fastest(&w, phase, l);
    let model = |l, phase| cellgov(l, phase);
    let (c_addi, m_addi) = (lwsync_cost(console, ADDI), lwsync_cost(model, ADDI));
    for phase in [FLUSH_STORES, FLUSHES] {
        let (c, m) = (lwsync_cost(console, phase), lwsync_cost(model, phase));
        assert!(
            c > LWSYNC_GROWTH * c_addi,
            "phase {phase}: an lwsync costs the console {c:.0} cycles, {c_addi:.0} beside addi"
        );
        // The model's known difference. This assertion goes red once the
        // model's `lwsync` waits for the sibling; assert it against the
        // console then.
        assert!(
            m < LWSYNC_GROWTH * m_addi,
            "phase {phase}: an lwsync now costs CellGov {m:.0} cycles, {m_addi:.0} beside addi"
        );
    }
}
