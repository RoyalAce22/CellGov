//! CellGov's vsrab count width, out-of-range splat index and vperm index
//! bits against the `ppu_vsplat_vsrab` console capture.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vsplat_vsrab";

#[test]
fn the_open_splat_and_shift_results_match_the_console() {
    assert_probe_matches(PROBE, 9);
}
