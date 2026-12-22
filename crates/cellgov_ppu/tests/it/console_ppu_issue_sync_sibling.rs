//! Checks the `ppu_issue_sync_sibling` console capture for barrier costs
//! when a sibling thread runs barriers or sends L2 requests. The main
//! thread runs no loads or stores, so its memory waits come from its sibling.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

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

const CHAIN: usize = 256;

const SIBLING_EXIT: u64 = 0x5157;

const SYNC: u32 = 0x7C00_04AC;
const LWSYNC: u32 = 0x7C20_04AC;
const EIEIO: u32 = 0x7C00_06AC;
const ADDI_R9: u32 = 0x3929_0001;
const ADDI_R11: u32 = 0x396B_0001;

/// Where the sibling's lines start in the replay's memory, and the value
/// its stores write.
const SIBLING_LINES: u64 = 0x8000 + 0x2_0000 + 8 * 128;
const V: u64 = 0x5354_4F52;

/// Iterations per replay phase. The warmup and timed phases are equal.
const REPLAYED: u64 = 8;

const ALONE: usize = 0;
const ADDI: usize = 1;
const SYNCS: usize = 2;
const LWSYNCS: usize = 3;
const SYNC_64: usize = 4;
const SYNC_256: usize = 5;
const FLUSH_STORES: usize = 6;
const FLUSHES: usize = 7;
const FLUSH_STORES_256: usize = 8;

const NONE_LOOP: usize = 0;
const SYNC_LOOP: usize = 1;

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

/// Fastest console run for the loop and phase, in cycles per iteration.
fn fastest(w: &[u64], phase: usize, l: usize) -> f64 {
    (w[2 * (LOOPS * phase + l)] * PPU_CYCLES_PER_TB_TICK) as f64 / ITER
}

fn bdnz_back(n: usize) -> u32 {
    0x4200_0000 | ((-4 * n as i32) as u32 & 0xFFFC)
}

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
        seeds: &[Seed::Ring(30, 0x4_0000, 0x1000, false)],
    }
}

/// Reconstructs one pass of the sibling loop from the built probe image.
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
            words.push(0x7D2C_4B78);
            for _ in 0..6 {
                words.extend([0x7C00_60AC, 0x398C_0080]);
            }
            if phase != FLUSHES {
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

/// CellGov cycles per iteration. Phase 0 has no sibling.
fn cellgov(l: usize, phase: usize) -> f64 {
    let beside = usize::from(phase != ALONE);
    let s = sibling(phase.max(ADDI));
    replay_beside_for(&main_replay(l), beside, &s, REPLAYED)
        .unwrap_or_else(|| panic!("loop {l} beside phase {phase} faults"))
}

/// Relative tolerance for a loop without a sibling, based on the fastest run.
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

/// Extra `sync` cycles per iteration over loop 0 in the same phase.
fn sync_cost(loop_cycles: impl Fn(usize, usize) -> f64, phase: usize) -> f64 {
    loop_cycles(SYNC_LOOP, phase) - loop_cycles(NONE_LOOP, phase)
}

/// Minimum relative increase in `sync` cost with sibling L2 misses
/// compared with a sibling that runs `addi`.
const MISS_GROWTH: f64 = 0.5;

#[test]
fn a_sync_waits_for_a_siblings_l2_misses_and_the_model_waits_less_than_the_console() {
    // The console `sync` waits for a sibling's `dcbf` and store misses.
    // The model sees at most one task per machine.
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
        // The model's barrier wait covers at most one task per sibling
        // machine and omits requests queued behind those tasks.
        assert!(
            m < c,
            "phase {phase}: CellGov's sync now costs {m:.0} cycles, the console's {c:.0}"
        );
    }
}

/// Minimum relative slowdown of loop 0 beside a sibling that runs
/// barriers, compared with one that runs `addi`.
const BLOCK_GROWTH: f64 = 0.25;

/// Relative tolerance for `sync` beside a sibling that runs barriers,
/// based on the cost of `sync` alone.
const OWN_SYNC_BAND: f64 = 0.15;

/// [CBE-Handbook p:320 s:10.7.2.10] A `sync` or an `lwsync` blocks both
/// threads until it completes.
///
#[test]
fn a_siblings_barriers_slow_the_whole_thread_on_the_console_and_not_in_the_model() {
    // The sibling's barrier slows loop 0. The main thread's own `sync`
    // costs about the same as it does alone.
    let w = console();
    let console = |l, phase| fastest(&w, phase, l);
    let c_addi = console(NONE_LOOP, ADDI);
    let m_addi = cellgov(NONE_LOOP, ADDI);
    let c_alone = sync_cost(console, ALONE);
    // Phase SYNCS spans 612 to 33377 cycles per iteration of loop 0.
    // Its fastest run is below the time beside `addi`, so the check omits it.
    let rows = [LWSYNCS, SYNC_64, SYNC_256];
    for phase in rows {
        let c = console(NONE_LOOP, phase);
        assert!(
            c > (1.0 + BLOCK_GROWTH) * c_addi,
            "phase {phase}: 256 addi take the console {c:.0} cycles, {c_addi:.0} beside addi"
        );
        // The model does not stall this thread for a sibling's barrier.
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

/// Minimum console `lwsync` cost beside sibling misses, as a multiple
/// of its cost beside `addi`.
const LWSYNC_GROWTH: f64 = 3.0;

/// Extra `lwsync` cycles per iteration over loop 0 in the same phase.
fn lwsync_cost(loop_cycles: impl Fn(usize, usize) -> f64, phase: usize) -> f64 {
    loop_cycles(3, phase) - loop_cycles(NONE_LOOP, phase)
}

#[test]
fn an_lwsync_waits_for_a_siblings_flush_misses_on_the_console_and_not_in_the_model() {
    // An `lwsync` waits for a sibling's `dcbf` misses on the console. The
    // model's `lwsync` waits for no task of the sibling.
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
        assert!(
            m < LWSYNC_GROWTH * m_addi,
            "phase {phase}: an lwsync now costs CellGov {m:.0} cycles, {m_addi:.0} beside addi"
        );
    }
}
