//! CellGov's PPU timing against the `ppu_issue_dcbf_miss_barrier_near`
//! console capture. Each loop is a `dcbf` of a line the L2 does not hold
//! (or none), a few dependent `addi`, an `lwsync` and 64 dependent `addi`
//! that the barrier holds.
//!
//! On the console, an `lwsync` right after such a `dcbf` takes about 12
//! cycles more than alone, and each pair of `addi` between them takes 4
//! cycles from that, until none is left: the `lwsync` holds the
//! instructions after it from the cycle the request of the `dcbf` leaves
//! the store queue.

use crate::console_ppu_issue_dcbf_miss_barrier_gap::{
    added_by_dcbf, cellgov_cycles, console_cycles, Case,
};
use crate::console_ppu_issue_timing::assert_loops_within_band;

const PROBE: &str = "ppu_issue_dcbf_miss_barrier_near";
const DONE: u64 = 0x5044_4E52;

const LWSYNC: u32 = 0x7C20_04AC;

/// The `addi` between the `dcbf` and the `lwsync` of each pair of loops.
const GAPS: [usize; 6] = [2, 4, 6, 8, 12, 16];

/// The cases of the capture, in order: each loop without the `dcbf`, then
/// with it.
fn cases() -> Vec<Case> {
    GAPS.iter()
        .flat_map(|&gap| [(false, gap, LWSYNC), (true, gap, LWSYNC)])
        .collect()
}

/// The largest share of the console's cycles that the model may differ by.
/// CellGov is within 0.7% of the console in every loop.
const BAND: f64 = 0.015;

/// The most cycles the model's addition of the `dcbf` may differ from the
/// console's: the console's time base resolves 0.6 cycles an iteration.
const SLACK: f64 = 3.0;

#[test]
fn each_loop_comes_within_the_band_of_the_console() {
    let cases = cases();
    let (console, cellgov) = (console_cycles(PROBE, DONE), cellgov_cycles(&cases));
    assert_loops_within_band(0..cases.len(), BAND, |k| cellgov[k], |k| console[k]);
}

#[test]
fn a_dcbf_adds_to_an_lwsync_the_cycles_its_request_still_has_in_the_store_queue() {
    let console = added_by_dcbf(&console_cycles(PROBE, DONE));
    let cellgov = added_by_dcbf(&cellgov_cycles(&cases()));
    assert_eq!(console.len(), GAPS.len(), "an addition for each gap");
    assert_eq!(cellgov.len(), GAPS.len(), "an addition for each gap");
    assert!(
        console[0] > 6.0 && console[2] < 2.0,
        "the capture's additions {console:?}"
    );
    for (pair, (c, m)) in console.iter().zip(&cellgov).enumerate() {
        assert!(
            (c - m).abs() < SLACK,
            "a dcbf adds {c:.1} cycles to an lwsync after {} addi on the console, {m:.1} in CellGov",
            GAPS[pair]
        );
    }
}
