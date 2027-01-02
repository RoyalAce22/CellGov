//! CellGov's six vector unpacks against the `ppu_vunpack` console
//! capture.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vunpack";

#[test]
fn the_unpacks_match_the_console() {
    assert_probe_matches(PROBE, 6);
}
