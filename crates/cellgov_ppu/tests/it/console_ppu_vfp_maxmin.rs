//! CellGov's vmaxfp and vminfp against the `ppu_vfp_maxmin` console
//! capture: signed zeros, NaN selection and flushed denormals.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vfp_maxmin";

#[test]
fn vmaxfp_and_vminfp_match_the_console() {
    assert_probe_matches(PROBE, 10);
}
