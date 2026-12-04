//! CellGov's `mtocrf` and `mfocrf` against the `ppu_ocrf_fxm` console
//! capture: `mtocrf` with several FXM bits writes the leftmost field only,
//! and `mfocrf` reads the whole CR for one-hot and multi-bit FXMs.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_ocrf_fxm";

#[test]
fn ocrf_moves_with_any_fxm_match_the_console() {
    assert_probe_matches(PROBE, 11);
}
