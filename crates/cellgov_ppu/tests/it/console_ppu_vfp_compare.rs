//! CellGov's vector float compares against the `ppu_vfp_compare` console
//! capture: vD and CR in both NJ modes.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vfp_compare";

#[test]
fn the_float_compares_and_their_cr6_match_the_console() {
    assert_probe_matches(PROBE, 44);
}
