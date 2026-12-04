//! CellGov's fixed-point instructions against the four fixed-point
//! console captures, case by case through the differential harness: the
//! arithmetic, the logic and compares, the rotates and shifts, and the
//! traps on conditions that do not hold.

use crate::console_cases::assert_probe_matches;

/// Each probe and its case count.
const PROBES: [(&str, usize); 4] = [
    ("ppu_fixed_point_arith", 1426),
    ("ppu_fixed_point_logic", 920),
    ("ppu_fixed_point_rotate", 1346),
    ("ppu_fixed_point_trap_quiet", 122),
];

#[test]
fn every_fixed_point_case_matches_the_console_on_both_runs() {
    for (probe, count) in PROBES {
        assert_probe_matches(probe, count);
    }
}
