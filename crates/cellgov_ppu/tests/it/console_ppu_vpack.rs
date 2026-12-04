//! CellGov's vector pack instructions against the `ppu_vpack` console
//! capture: vD and the VSCR each leaves.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vpack";

#[test]
fn the_pack_ops_and_their_sat_match_the_console() {
    assert_probe_matches(PROBE, 21);
}
