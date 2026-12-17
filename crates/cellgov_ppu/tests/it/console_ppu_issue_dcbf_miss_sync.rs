//! CellGov's PPU timing against the `ppu_issue_dcbf_miss_sync` console
//! capture. Each loop is some `dcbf` of lines the L2 does not hold, some
//! dependent `addi`, one barrier and 64 dependent `addi` that the barrier
//! holds. The barrier is a `sync`, an `lwsync` or an `isync`.
//!
//! On the console, a `dcbf` of a line the L2 does not hold delays the
//! `sync` after it, from the `dcbf`, by about a hundred cycles. The wait
//! is the same for the `dcbfl` form and for two such lines, and an
//! `lwsync` or an `isync` does not wait for it. The `addi` between the
//! `dcbf` and the `sync` count towards the wait. The `dcbf` itself costs
//! the console about 12 cycles before an `lwsync` or an `isync`, which
//! CellGov does not charge.

use crate::console_ppu_issue_timing::{
    assert_known_differences, assert_loops_within_band, replay_beside_for, Replay, Seed, Sibling,
    Side,
};
use cellgov_ps3_abi::hw::ppu_issue::PPU_CYCLES_PER_TB_TICK;

const PROBE: &str = "ppu_issue_dcbf_miss_sync";

/// The payload's words, and its last word when the probe ran every case.
const WORDS: usize = 30;
const DONE: u64 = 0x5044_4D53;

/// The line the loops flush, in the replay's memory.
const FLUSH: u64 = 0x1_0000;

/// The instructions of a loop.
const DCBF_R3: u32 = 0x7C00_18AC;
const DCBF_R4: u32 = 0x7C00_20AC;
const DCBFL_R3: u32 = 0x7C20_18AC;
const SYNC: u32 = 0x7C00_04AC;
const LWSYNC: u32 = 0x7C20_04AC;
const ISYNC: u32 = 0x4C00_012C;
const ADDI: u32 = 0x3929_0001;

/// The dependent `addi` after the barrier.
const CHAIN: usize = 64;

/// A loop's flushes, its `addi` between them and the barrier, and the
/// barrier, in the capture's case order.
const CASES: [(&[u32], usize, u32); 12] = [
    (&[], 0, SYNC),
    (&[DCBF_R3], 0, SYNC),
    (&[DCBFL_R3], 0, SYNC),
    (&[DCBF_R3, DCBF_R4], 0, SYNC),
    (&[], 0, LWSYNC),
    (&[DCBF_R3], 0, LWSYNC),
    (&[], 0, ISYNC),
    (&[DCBF_R3], 0, ISYNC),
    (&[], 40, SYNC),
    (&[DCBF_R3], 40, SYNC),
    (&[], 100, SYNC),
    (&[DCBF_R3], 100, SYNC),
];

/// The cases' indices in [`CASES`], by what they time.
const SYNC_ALONE: usize = 0;
const SYNC_AFTER_DCBF: usize = 1;
const SYNC_AFTER_DCBFL: usize = 2;
const SYNC_AFTER_TWO: usize = 3;
const LWSYNC_ALONE: usize = 4;
const LWSYNC_AFTER_DCBF: usize = 5;
const ISYNC_ALONE: usize = 6;
const ISYNC_AFTER_DCBF: usize = 7;
const SHORT_GAP_ALONE: usize = 8;
const SHORT_GAP_AFTER_DCBF: usize = 9;
const LONG_GAP_ALONE: usize = 10;
const LONG_GAP_AFTER_DCBF: usize = 11;

/// The loop of case `c`, as the built image holds it: the flushes, the
/// `addi`, the barrier, [`CHAIN`] `addi`, then `bdnz`.
fn body((flushes, gap, barrier): (&[u32], usize, u32)) -> Vec<u32> {
    let mut words = flushes.to_vec();
    words.extend(std::iter::repeat_n(ADDI, gap));
    words.push(barrier);
    words.extend(std::iter::repeat_n(ADDI, CHAIN));
    let back = 4 * words.len() as i32;
    words.push(0x4200_0000 | (back.wrapping_neg() as u32 & 0xFFFC));
    words
}

/// The replay of case `c`: r3 and r4 are the lines the flushes name.
fn case(c: usize) -> Replay {
    let seeds = vec![
        Seed::Gpr(3, FLUSH),
        Seed::Gpr(4, FLUSH + 128),
        Seed::Ring(30, 0x2_0000, 0x1000, false),
    ];
    Replay {
        loop_index: c,
        words: Box::leak(body(CASES[c]).into_boxed_slice()),
        seeds: Box::leak(seeds.into_boxed_slice()),
    }
}

/// Each case's smallest cycles an iteration on the console.
fn console() -> Vec<f64> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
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
    assert_eq!(word(WORDS - 1), DONE, "the probe ran every case");
    let iterations = word(1);
    (0..CASES.len())
        .map(|c| (word(4 + 2 * c) * PPU_CYCLES_PER_TB_TICK) as f64 / iterations as f64)
        .collect()
}

/// No sibling: each loop replays alone.
const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// Iterations each replay times, after as many that warm it.
const LOOPS: u64 = 8;

/// Each case's cycles an iteration in CellGov.
fn cellgov() -> Vec<f64> {
    (0..CASES.len())
        .map(|c| {
            replay_beside_for(&case(c), 0, &ALONE, LOOPS)
                .unwrap_or_else(|| panic!("case {c} faults"))
        })
        .collect()
}

/// The cycles case `with` takes over case `without`.
fn added(cycles: &[f64], with: usize, without: usize) -> f64 {
    cycles[with] - cycles[without]
}

/// The largest share of the console's cycles that the model may differ by.
const BAND: f64 = 0.05;

/// The loops the model holds below the console by more than [`BAND`]: the
/// console takes about 12 cycles an iteration more for a `dcbf` before an
/// `lwsync` or an `isync` than for the barrier alone. The model gives the
/// `dcbf` one.
const UNDER: [usize; 2] = [LWSYNC_AFTER_DCBF, ISYNC_AFTER_DCBF];

#[test]
fn each_other_loop_comes_within_the_band_of_the_console() {
    let (console, cellgov) = (console(), cellgov());
    let held = (0..CASES.len()).filter(|k| !UNDER.contains(k));
    assert_loops_within_band(held, BAND, |k| cellgov[k], |k| console[k]);
}

#[test]
fn a_dcbf_before_an_lwsync_or_an_isync_takes_the_console_longer_than_cellgov() {
    let (console, cellgov) = (console(), cellgov());
    assert_known_differences(
        UNDER.map(|k| (k, Side::Under)),
        BAND,
        |k| cellgov[k],
        |k| console[k],
    );
}

/// The fewest cycles a `dcbf` must add to a `sync` loop to count as a
/// wait, and the most it may add to a loop that does not wait.
const WAIT: f64 = 80.0;
const NO_WAIT: f64 = 30.0;

#[test]
fn a_sync_waits_for_a_dcbf_of_a_line_the_l2_does_not_hold_by_the_same_cycles_for_each_form() {
    for (who, cycles) in [("console", console()), ("CellGov", cellgov())] {
        for (with, without, what) in [
            (SYNC_AFTER_DCBF, SYNC_ALONE, "a dcbf"),
            (SYNC_AFTER_DCBFL, SYNC_ALONE, "a dcbfl"),
            (SYNC_AFTER_TWO, SYNC_ALONE, "two dcbf"),
        ] {
            let more = added(&cycles, with, without);
            assert!(more > WAIT, "{who}: {what} adds {more:.0} cycles to a sync");
        }
        let (dcbf, dcbfl, two) = (
            added(&cycles, SYNC_AFTER_DCBF, SYNC_ALONE),
            added(&cycles, SYNC_AFTER_DCBFL, SYNC_ALONE),
            added(&cycles, SYNC_AFTER_TWO, SYNC_ALONE),
        );
        assert!(
            (dcbfl - dcbf).abs() < NO_WAIT,
            "{who}: a dcbfl adds {dcbfl:.0} cycles, a dcbf {dcbf:.0}"
        );
        assert!(
            (two - dcbf).abs() < NO_WAIT,
            "{who}: two dcbf add {two:.0} cycles, one {dcbf:.0}"
        );
    }
}

#[test]
fn an_lwsync_or_an_isync_does_not_wait_for_a_dcbf_of_a_line_the_l2_does_not_hold() {
    for (who, cycles) in [("console", console()), ("CellGov", cellgov())] {
        for (with, without, what) in [
            (LWSYNC_AFTER_DCBF, LWSYNC_ALONE, "lwsync"),
            (ISYNC_AFTER_DCBF, ISYNC_ALONE, "isync"),
        ] {
            let more = added(&cycles, with, without);
            assert!(
                more < NO_WAIT,
                "{who}: a dcbf adds {more:.0} cycles to an {what}"
            );
        }
    }
}

#[test]
fn the_cycles_between_a_dcbf_and_a_sync_count_towards_the_wait() {
    for (who, cycles) in [("console", console()), ("CellGov", cellgov())] {
        let none = added(&cycles, SYNC_AFTER_DCBF, SYNC_ALONE);
        let short = added(&cycles, SHORT_GAP_AFTER_DCBF, SHORT_GAP_ALONE);
        let long = added(&cycles, LONG_GAP_AFTER_DCBF, LONG_GAP_ALONE);
        assert!(
            short < none - NO_WAIT,
            "{who}: a dcbf adds {short:.0} cycles to a sync after 40 addi, {none:.0} to one after none"
        );
        assert!(
            long < NO_WAIT,
            "{who}: a dcbf adds {long:.0} cycles to a sync after 100 addi"
        );
    }
}
