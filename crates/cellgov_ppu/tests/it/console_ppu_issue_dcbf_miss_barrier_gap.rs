//! CellGov's PPU timing against the `ppu_issue_dcbf_miss_barrier_gap`
//! console capture. Each loop is a `dcbf` of a line the L2 does not hold
//! (or none), some dependent `addi`, an `lwsync` or an `isync`, and 64
//! dependent `addi` that the barrier holds.
//!
//! On the console, a `dcbf` adds nothing to an `lwsync` or an `isync`
//! that comes 20 `addi` or more after it: the request has left the store
//! queue by then.

use crate::console_ppu_issue_timing::{
    assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

/// The instructions of a loop.
const DCBF_R3: u32 = 0x7C00_18AC;
const LWSYNC: u32 = 0x7C20_04AC;
const ISYNC: u32 = 0x4C00_012C;
const ADDI: u32 = 0x3929_0001;

/// The dependent `addi` after the barrier.
const CHAIN: usize = 64;

/// The line the loops flush, in the replay's memory.
const FLUSH: u64 = 0x1_0000;

/// A loop: whether it opens with a `dcbf`, its `addi` between that and
/// the barrier, and the barrier.
pub(crate) type Case = (bool, usize, u32);

/// The cases of the `ppu_issue_dcbf_miss_barrier_gap` capture, in order:
/// each loop without the `dcbf`, then with it.
const CASES: [Case; 12] = [
    (false, 20, LWSYNC),
    (true, 20, LWSYNC),
    (false, 40, LWSYNC),
    (true, 40, LWSYNC),
    (false, 100, LWSYNC),
    (true, 100, LWSYNC),
    (false, 200, LWSYNC),
    (true, 200, LWSYNC),
    (false, 40, ISYNC),
    (true, 40, ISYNC),
    (false, 100, ISYNC),
    (true, 100, ISYNC),
];

/// The loop of `case`, as the built image holds it, then `bdnz`.
fn body((flush, gap, barrier): Case) -> Vec<u32> {
    let mut words = if flush { vec![DCBF_R3] } else { vec![] };
    words.extend(std::iter::repeat_n(ADDI, gap));
    words.push(barrier);
    words.extend(std::iter::repeat_n(ADDI, CHAIN));
    let back = 4 * words.len() as i32;
    words.push(0x4200_0000 | (back.wrapping_neg() as u32 & 0xFFFC));
    words
}

/// The replay of loop `index` of `cases`: r3 is the line the `dcbf` names.
fn replay(index: usize, case: Case) -> Replay {
    let seeds = vec![Seed::Gpr(3, FLUSH), Seed::Ring(30, 0x2_0000, 0x1000, false)];
    Replay {
        loop_index: index,
        words: Box::leak(body(case).into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// No sibling: each loop replays alone.
const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// Iterations each replay times, after as many that warm it.
const LOOPS: u64 = 8;

/// Each of `cases`' cycles an iteration in CellGov.
pub(crate) fn cellgov_cycles(cases: &[Case]) -> Vec<f64> {
    cases
        .iter()
        .enumerate()
        .map(|(i, &case)| {
            replay_beside_for(&replay(i, case), 0, &ALONE, LOOPS)
                .unwrap_or_else(|| panic!("case {i} faults"))
        })
        .collect()
}

/// Each case's smallest cycles an iteration on the console, from the
/// 30-word payload of `probe` that ends with the word `done`.
pub(crate) fn console_cycles(probe: &str, done: u64) -> Vec<f64> {
    const WORDS: usize = 30;
    let path = cellgov_micro_suite::required_capture!(probe, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 4 * WORDS);
    let word = |i: usize| {
        u64::from(u32::from_be_bytes(
            p[4 * i..4 * i + 4].try_into().expect("4"),
        ))
    };
    assert_eq!(word(2), CHAIN as u64, "the probe's chain");
    assert_eq!(word(WORDS - 2), 1, "every loop counted its addi");
    assert_eq!(word(WORDS - 1), done, "the probe ran every case");
    let iterations = word(1);
    (0..12)
        .map(|c| (word(4 + 2 * c) * PPU_CYCLES_PER_TB_TICK) as f64 / iterations as f64)
        .collect()
}

/// The cycles each `dcbf` loop takes over the loop without it, for a
/// capture or a model whose cases come in such pairs.
pub(crate) fn added_by_dcbf(cycles: &[f64]) -> Vec<f64> {
    cycles.chunks(2).map(|pair| pair[1] - pair[0]).collect()
}

const PROBE: &str = "ppu_issue_dcbf_miss_barrier_gap";
const DONE: u64 = 0x5044_4247;

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.05;

/// The most cycles a `dcbf` may add to a barrier that comes 20 `addi` or
/// more after it. The console's time base resolves 0.6 cycles an
/// iteration.
const NONE: f64 = 2.0;

#[test]
fn each_loop_comes_within_the_band_of_the_console() {
    let (console, cellgov) = (console_cycles(PROBE, DONE), cellgov_cycles(&CASES));
    assert_loops_within_band(0..CASES.len(), BAND, |k| cellgov[k], |k| console[k]);
}

#[test]
fn a_dcbf_of_a_line_the_l2_does_not_hold_adds_nothing_to_an_lwsync_or_an_isync_20_addi_later() {
    for (who, cycles) in [
        ("console", console_cycles(PROBE, DONE)),
        ("CellGov", cellgov_cycles(&CASES)),
    ] {
        for (pair, added) in added_by_dcbf(&cycles).into_iter().enumerate() {
            let (_, gap, barrier) = CASES[2 * pair];
            assert!(
                added.abs() < NONE,
                "{who}: a dcbf adds {added:.1} cycles to the barrier {barrier:#x} after {gap} addi"
            );
        }
    }
}
