//! CellGov's integer vector multiply-add and multiply-sum instructions
//! against the `ppu_vmul_add_sum` console capture: vD and the VSCR each
//! leaves.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vmul_add_sum";

#[test]
fn the_multiply_adds_and_sums_and_their_sat_match_the_console() {
    assert_probe_matches(PROBE, 16);
}
