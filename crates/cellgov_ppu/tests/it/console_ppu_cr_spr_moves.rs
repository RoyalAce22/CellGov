//! CellGov's condition-register logical instructions and moves, and its
//! special-purpose register moves, against their console captures, case
//! by case through the differential harness.

use crate::console_cases::assert_probe_matches;

/// Each probe and its case count.
const PROBES: [(&str, usize); 2] = [("ppu_cr_moves", 169), ("ppu_spr_moves", 32)];

#[test]
fn every_cr_and_spr_move_case_matches_the_console_on_both_runs() {
    for (probe, count) in PROBES {
        assert_probe_matches(probe, count);
    }
}
