//! Checks load and store timing around `eieio` and `lwsync` against `ppu_issue_eieio_load_split`.
//! The control loops vary whether the flush targets the store's line or its neighbor.

use crate::console_ppu_issue_store_miss_eieio::{
    cellgov_cycles, console_cycles, EIEIO, LWSYNC, LWZ, STW, X,
};
use crate::console_ppu_issue_timing::assert_cases_within_band;
use cellgov_ps3_abi::hw::ppu_issue::PPU_STORE_MISS_FETCH_CYCLES;

const PROBE: &str = "ppu_issue_eieio_load_split";

/// The payload's words.
const WORDS: usize = 34;

/// The payload's last word when the probe wrote every word.
const DONE: u64 = 0x5045_4C53;

/// The cases in the probe's order: the body after `dcbf 0,r3; sync`, and
/// the line the loop flushes.
const CASES: [(&[u32], u64); 14] = [
    (&[STW], X),
    (&[STW], X + 0x80),
    (&[STW, EIEIO], X),
    (&[STW, EIEIO], X + 0x80),
    (&[STW, LWZ], X),
    (&[STW, LWZ], X + 0x80),
    (&[STW, EIEIO, LWZ], X),
    (&[STW, EIEIO, LWZ], X + 0x80),
    (&[STW, LWSYNC], X),
    (&[STW, LWSYNC], X + 0x80),
    (&[STW, LWSYNC, LWZ], X),
    (&[STW, LWSYNC, LWZ], X + 0x80),
    (&[STW, LWZ, EIEIO], X),
    (&[STW, LWZ, EIEIO], X + 0x80),
];

/// The console's cycles an iteration for each case.
fn console() -> Vec<f64> {
    console_cycles(PROBE, WORDS, DONE, CASES.len())
}

fn cellgov() -> Vec<f64> {
    cellgov_cycles(&CASES)
}
#[test]
fn an_eieio_after_a_store_miss_adds_less_than_half_the_lines_trip() {
    let fetch = PPU_STORE_MISS_FETCH_CYCLES as f64;
    let pairs = [
        (2, 0, "before no load"),
        (6, 4, "before the load"),
        (12, 4, "after the load"),
    ];
    let console = console();
    for (who, cycles) in [("console", console), ("CellGov", cellgov())] {
        for (with, without, place) in pairs {
            let adds = cycles[with] - cycles[without];
            assert!(
                adds < fetch / 2.0,
                "{who}: an eieio {place} adds {adds:.0} cycles to a store miss's loop",
            );
        }
    }
}

/// Maximum relative difference from console cycles.
const BAND: f64 = 0.20;

#[test]
fn each_case_comes_within_the_band_of_the_console() {
    let console = console();
    assert_cases_within_band(&cellgov(), &console, BAND);
}
