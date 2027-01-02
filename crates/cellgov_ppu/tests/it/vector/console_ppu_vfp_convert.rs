//! CellGov's vcfsx, vcfux, vctsxs and vctuxs against the
//! `ppu_vfp_convert` console capture: ties, word edges, saturation and
//! SAT, NaNs, infinities and denormals in both NJ modes.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vfp_convert";

#[test]
fn the_conversions_match_the_console() {
    assert_probe_matches(PROBE, 46);
}
