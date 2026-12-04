//! CellGov's vmaddfp and vnmsubfp against the `ppu_vfp_madd` console
//! capture: NaN precedence, single rounding, zero signs, the vnmsubfp
//! negation and tiny values in both NJ modes.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vfp_madd";

#[test]
fn vmaddfp_and_vnmsubfp_match_the_console() {
    assert_probe_matches(PROBE, 16);
}
