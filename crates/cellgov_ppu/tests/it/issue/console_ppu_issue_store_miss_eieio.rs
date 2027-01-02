//! Checks the `ppu_issue_store_miss_eieio` console capture for waits after
//! a store miss. The dependent chain outlasts the fetch, so the fetch adds
//! time only if an instruction waits for the line.

use crate::console_ppu_issue_timing::{
    assert_cases_within_band, replay_beside_for, Replay, Seed, Sibling,
};
use cellgov_ps3_abi::hw::ppu_issue::{PPU_CYCLES_PER_TB_TICK, PPU_STORE_MISS_FETCH_CYCLES};

const PROBE: &str = "ppu_issue_store_miss_eieio";

const WORDS: usize = 28;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5053_4D45;

/// The line every store writes, in the replay's memory.
pub(crate) const X: u64 = 0x8000;

const Y: u64 = X + 0x100;

const V: u64 = 0x5354_4F52;

const DCBF: u32 = 0x7C00_18AC;
pub(crate) const SYNC: u32 = 0x7C00_04AC;
pub(crate) const LWSYNC: u32 = 0x7C20_04AC;
pub(crate) const STW: u32 = 0x9104_0000;
pub(crate) const EIEIO: u32 = 0x7C00_06AC;
pub(crate) const LWZ: u32 = 0x8125_0000;
const ADDI: u32 = 0x3929_0001;

/// The dependent `addi` after the body.
pub(crate) const CHAIN: usize = 256;

/// Loop bodies and flushed lines in console payload order.
const CASES: [(&[u32], u64); 11] = [
    (&[STW, EIEIO], X),
    (&[STW, EIEIO], X + 0x80),
    (&[STW, EIEIO, LWZ], X),
    (&[STW, EIEIO, LWZ], X + 0x80),
    (&[STW, LWZ], X),
    (&[STW, LWZ], X + 0x80),
    (&[STW, SYNC], X),
    (&[STW, SYNC], X + 0x80),
    (&[STW], X + 0x80),
    (&[EIEIO], X + 0x80),
    (&[], X + 0x80),
];

/// Reconstructs the built loop with the flush address in `r3`.
/// Registers `r4`, `r5` and `r8` hold the store address, load address and
/// store value.
pub(crate) fn flush_store_loop(index: usize, body: &[u32], flushed: u64) -> Replay {
    let mut words = vec![DCBF, SYNC];
    words.extend_from_slice(body);
    words.extend(std::iter::repeat_n(ADDI, CHAIN));
    let back = (words.len() * 4) as u32;
    words.push(0x4200_0000 | (back.wrapping_neg() & 0xFFFC));
    Replay {
        loop_index: index,
        words: Box::leak(words.into_boxed_slice()),
        seeds: Box::leak(
            vec![
                Seed::Gpr(3, flushed),
                Seed::Gpr(4, X),
                Seed::Gpr(5, Y),
                Seed::Gpr(8, V),
            ]
            .into_boxed_slice(),
        ),
    }
}

/// Reads the fastest console run for each case, in cycles per iteration.
/// The big-endian payload ends with the held-word flag and `done`.
pub(crate) fn console_cycles(probe: &str, words: usize, done: u64, cases: usize) -> Vec<f64> {
    let path = cellgov_micro_suite::required_capture!(probe, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let p = &observation.memory_regions[0].data;
    assert_eq!(p.len(), 4 * words);
    let word = |i: usize| {
        u64::from(u32::from_be_bytes(
            p[4 * i..4 * i + 4].try_into().expect("4"),
        ))
    };
    assert_eq!(4 + 2 * cases + 2, words, "the payload holds every case");
    assert_eq!(word(2), CHAIN as u64, "the probe's chain");
    assert_eq!(word(words - 2), 1, "the stored word held");
    assert_eq!(word(words - 1), done, "the probe wrote every word");
    let iterations = word(1);
    (0..cases)
        .map(|c| (word(4 + 2 * c) * PPU_CYCLES_PER_TB_TICK) as f64 / iterations as f64)
        .collect()
}

fn console() -> Vec<f64> {
    console_cycles(PROBE, WORDS, DONE, CASES.len())
}

const ALONE: Sibling = Sibling {
    words: &[],
    seeds: &[],
};

/// Iterations per replay phase. Each replayed loop gives the same cycles
/// at 8 as at 512.
const LOOPS: u64 = 8;

/// Returns CellGov cycles per iteration in case order.
pub(crate) fn cellgov_cycles(cases: &[(&[u32], u64)]) -> Vec<f64> {
    cases
        .iter()
        .enumerate()
        .map(|(c, &(body, flushed))| {
            replay_beside_for(&flush_store_loop(c, body, flushed), 0, &ALONE, LOOPS)
                .unwrap_or_else(|| panic!("case {c} faults"))
        })
        .collect()
}

fn cellgov() -> Vec<f64> {
    cellgov_cycles(&CASES)
}
/// Extra cycles in case `c` when the flush targets the store's line.
fn wait(cycles: &[f64], c: usize) -> f64 {
    cycles[c] - cycles[c + 1]
}

#[test]
fn a_sync_after_a_store_miss_waits_for_the_line_and_an_eieio_does_not() {
    let fetch = PPU_STORE_MISS_FETCH_CYCLES as f64;
    let console = console();
    for (who, cycles) in [("console", console), ("CellGov", cellgov())] {
        let (eieio, sync) = (wait(&cycles, 0), wait(&cycles, 6));
        assert!(
            sync > fetch / 2.0 && eieio < fetch / 2.0,
            "{who}: a store miss adds {sync:.0} cycles to a sync and {eieio:.0} to an eieio",
        );
    }
}

#[test]
fn an_eieio_does_not_hold_a_younger_load_for_a_store_missed_line() {
    let fetch = PPU_STORE_MISS_FETCH_CYCLES as f64;
    let console = console();
    for (who, cycles) in [("console", console), ("CellGov", cellgov())] {
        let load = wait(&cycles, 2);
        assert!(
            load < fetch / 2.0,
            "{who}: a store miss adds {load:.0} cycles to a load after an eieio",
        );
    }
}

/// Allowed cost of `eieio` without a store miss, in cycles per iteration.
/// The capture measures 2 cycles after a store and zero in isolation.
const EIEIO_ADDS: f64 = 8.0;

#[test]
fn an_eieio_after_a_store_to_a_held_line_or_alone_adds_under_eight_cycles() {
    let console = console();
    for (who, cycles) in [("console", console), ("CellGov", cellgov())] {
        let (after_store, alone) = (cycles[1] - cycles[8], cycles[9] - cycles[10]);
        assert!(
            after_store.abs() < EIEIO_ADDS && alone.abs() < EIEIO_ADDS,
            "{who}: an eieio adds {after_store:.1} cycles after a store and {alone:.1} alone",
        );
    }
}

/// Allowed relative difference from the console timing.
const BAND: f64 = 0.20;

#[test]
fn each_case_comes_within_the_band_of_the_console() {
    let console = console();
    assert_cases_within_band(&cellgov(), &console, BAND);
}
