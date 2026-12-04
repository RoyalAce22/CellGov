//! CellGov's saturating vector adds and subtracts against the
//! `ppu_vadd_sub_sat` console capture: vD and the VSCR each leaves.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vadd_sub_sat";

#[test]
fn the_saturating_adds_and_subtracts_and_their_sat_match_the_console() {
    assert_probe_matches(PROBE, 19);
}
