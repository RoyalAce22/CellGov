//! CellGov's PPU timing against the `ppu_issue_touch_sibling_limit`
//! console capture. Each pass of a main-thread loop takes the next 64 KB
//! group of a ring that the L2 never holds, then:
//! - loop 0: one touch of a memory line, a load of a memory line, the
//!   multiply chain;
//! - loop 1: eight touches, the load, the chain;
//! - loop 2: eight touches, the chain;
//! - loop 3: the load, the chain.
//!
//! Each loop runs alone and beside a sibling thread of `addi` or of
//! back-to-back runs of eight touches of memory lines. The sibling's
//! lines lie in other L2 congruence classes than the main thread's, or
//! in the classes of the main thread's touches.
//!
//! [CBE-Handbook p:143 s:6.1.5.6] one field of the L2's mode setup caps the read-and-claim machines that prefetches use.
//! [CBE-Handbook p:131 s:6.1] the L1 and L2 caches are shared by the two PPE threads.
//!
//! The limit on the read-and-claim machines that touches use is
//! therefore one limit for both threads, and counts the touches of both.
//! So the sibling's touches leave the main thread's load a free machine,
//! on the console and in CellGov.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_LOAD_MISS_RC_CYCLES};

/// The probe whose console capture this file replays.
const PROBE: &str = "ppu_issue_touch_sibling_limit";

/// The payload's words, and its last word when the probe wrote every
/// word.
const WORDS: usize = 93;
const DONE: u64 = 0x5054_5342;

/// The phases, and the main thread's loops in each.
const PHASES: usize = 4;
const LOOPS: usize = 4;

/// log2 of each loop's iterations on the console.
const ITER_LOG2: u32 = 8;

/// The phases: no sibling, a sibling of `addi`, and a sibling of touches
/// in other L2 congruence classes or in the main thread's classes.
const NONE: usize = 0;
const ADDI: usize = 1;
const OTHER: usize = 2;
const SAME: usize = 3;

/// The loop of eight touches and the load, and the loop of the load
/// alone.
const EIGHT_LOAD: usize = 1;
const LOAD: usize = 3;

/// `rlwinm r26,r27,16,10,15`, `add r26,r26,r28`, `addi r27,r27,1`,
/// `mr r25,r26`: the next 64 KB group of the ring.
const GROUP: [u32; 4] = [0x577a_829e, 0x7f5a_e214, 0x3b7b_0001, 0x7f59_d378];
/// `dcbt 0,r26`, `addi r26,r26,128`.
const TOUCH: [u32; 2] = [0x7c00_d22c, 0x3b5a_0080];
/// `ld r11,2048(r25)`, `add r12,r12,r11`: the group's line in class 16.
const LOAD_WORDS: [u32; 2] = [0xe979_0800, 0x7d8c_5a14];
/// `mulld r12,r12,r15`.
const MULLD: u32 = 0x7d8c_79d2;
/// The multiply chain of a main-thread pass.
const CHAIN: usize = 80;

/// Where the replay places the main ring and the sibling's ring, and the
/// bytes of each: 64 groups of 64 KB.
const MAIN_RING: u64 = 0x80_0000;
const SIBLING_RING: u64 = 0x100_0000;
const RING: u64 = 64 * 0x1_0000;
/// Where the phase 2 sibling's touches start in a group: class 256.
const OTHER_CLASSES: u64 = 0x8000;

/// The `bdnz` that branches back over `n` words.
fn bdnz_back(n: usize) -> u32 {
    0x4200_0000 | ((-4 * n as i32) as u32 & 0xFFFC)
}

/// A pass of `touches` touches, the load when `load`, and `chain`
/// multiplies, then the `bdnz`, as the built image holds it.
fn pass(touches: usize, load: bool, chain: usize) -> Vec<u32> {
    let mut words = GROUP.to_vec();
    for _ in 0..touches {
        words.extend(TOUCH);
    }
    if load {
        words.extend(LOAD_WORDS);
    }
    words.extend(std::iter::repeat_n(MULLD, chain));
    words.push(bdnz_back(words.len()));
    words
}

/// The main thread's loop `l`.
fn main_replay(l: usize) -> Replay {
    let (touches, load) = [(1, true), (8, true), (8, false), (0, true)][l];
    let seeds = vec![
        Seed::Gpr(12, 1),
        Seed::Gpr(15, 1),
        Seed::Gpr(27, 0),
        Seed::Gpr(28, MAIN_RING),
        // Sizes the replay's memory past the sibling's ring.
        Seed::Ring(30, SIBLING_RING + RING, 0x1_0000, false),
    ];
    Replay {
        loop_index: l,
        words: Box::leak(pass(touches, load, CHAIN).into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// The sibling of `phase`: four independent `addi` and a `bdnz`, a pass
/// of eight touches, or no loop.
fn sibling(phase: usize) -> Sibling {
    match phase {
        ADDI => Sibling {
            words: &[
                0x3a31_0001,
                0x3a52_0001,
                0x3a73_0001,
                0x3a94_0001,
                0x4200_fff0,
            ],
            seeds: &[],
        },
        OTHER | SAME => {
            let first = if phase == OTHER { OTHER_CLASSES } else { 0 };
            let seeds = vec![Seed::Gpr(27, 0), Seed::Gpr(28, SIBLING_RING + first)];
            Sibling {
                words: Box::leak(pass(8, false, 0).into_boxed_slice()),
                seeds: Box::leak(seeds.into_boxed_slice()),
            }
        }
        _ => Sibling {
            words: &[],
            seeds: &[],
        },
    }
}

/// The iterations that each replay times, after as many iterations that warm it.
const REPLAYED: u64 = 32;

/// Loop `l`'s cycles an iteration in CellGov in `phase`.
fn cellgov(phase: usize, l: usize) -> f64 {
    let beside = usize::from(phase != NONE);
    replay_beside_for(&main_replay(l), beside, &sibling(phase), REPLAYED)
        .unwrap_or_else(|| panic!("phase {phase} loop {l} faults"))
}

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
    assert_eq!((w[89], w[90]), (8, u64::from(ITER_LOG2)));
    assert_eq!(w[91], 0, "both rings are 64 KB aligned");
    for phase in 1..PHASES {
        assert_eq!(w[84 + phase], 1, "the sibling of phase {phase} ran");
    }
    w
}

/// Loop `l` of `phase`'s fastest run on the console, in cycles an
/// iteration.
fn fastest(w: &[u64], phase: usize, l: usize) -> f64 {
    (w[2 * (LOOPS * phase + l)] * PPU_CYCLES_PER_TB_TICK) as f64 / f64::from(1u32 << ITER_LOG2)
}

/// The largest share of the console's cycles that the model may differ by
/// for a loop alone.
const BAND: f64 = 0.15;

#[test]
fn each_loop_alone_replays_within_the_band_of_the_console() {
    let w = console_words();
    assert_loops_within_band(
        0..LOOPS,
        BAND,
        |l| cellgov(NONE, l),
        |l| fastest(&w, NONE, l),
    );
}

#[test]
fn a_load_from_memory_beside_a_sibling_s_touches_waits_for_no_machine_on_the_console_or_in_cellgov()
{
    let w = console_words();
    // A wait for a machine that the sibling's touches hold would add a
    // load's whole task to the pass.
    let half_task = PPU_LOAD_MISS_RC_CYCLES as f64 / 2.0;
    let (console_addi, model_addi) = (fastest(&w, ADDI, LOAD), cellgov(ADDI, LOAD));
    for phase in [OTHER, SAME] {
        let console = fastest(&w, phase, LOAD) - console_addi;
        let model = cellgov(phase, LOAD) - model_addi;
        assert!(
            console < half_task && model < half_task,
            "phase {phase}: the sibling's touches add {console:.0} cycles to the console's \
             pass and {model:.0} to CellGov's, half a task is {half_task:.0}"
        );
    }
}

/// How many times the cycles that a touching sibling adds to the console's
/// pass of eight touches and a load may exceed the cycles it adds to the
/// model's.
const TOUCHES_SHORT_BY: f64 = 2.0;

#[test]
fn eight_touches_beside_a_sibling_s_touches_slow_the_console_s_pass_more_than_the_model_s() {
    let w = console_words();
    let (console_addi, model_addi) = (fastest(&w, ADDI, EIGHT_LOAD), cellgov(ADDI, EIGHT_LOAD));
    for phase in [OTHER, SAME] {
        let console = fastest(&w, phase, EIGHT_LOAD) - console_addi;
        let model = cellgov(phase, EIGHT_LOAD) - model_addi;
        // The model's known difference: its touches take any free
        // machine, so they do not wait while the sibling's touches fill
        // the limit. This assertion goes red once the model's pass grows
        // as the console's does; assert the two within a band then.
        assert!(
            model > 0.0 && console > TOUCHES_SHORT_BY * model,
            "phase {phase}: the sibling's touches add {console:.0} cycles to the console's \
             pass and {model:.0} to CellGov's"
        );
    }
}
