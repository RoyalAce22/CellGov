//! CellGov's vrfin, vrfiz, vrfip and vrfim against the `ppu_vfp_rfi`
//! console capture: ties, large values, zero signs, specials and
//! denormals in both NJ modes.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vfp_rfi";

#[test]
fn the_round_to_integer_ops_match_the_console() {
    assert_probe_matches(PROBE, 32);
}
