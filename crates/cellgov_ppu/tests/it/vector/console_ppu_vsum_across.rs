//! CellGov's vector sum-across instructions against the
//! `ppu_vsum_across` console capture: vD and the VSCR each leaves.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vsum_across";

#[test]
fn the_sum_across_ops_and_their_sat_match_the_console() {
    assert_probe_matches(PROBE, 14);
}
