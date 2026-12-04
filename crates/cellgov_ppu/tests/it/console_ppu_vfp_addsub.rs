//! CellGov's vaddfp and vsubfp against the `ppu_vfp_addsub` console
//! capture: rounding, overflow, NaNs, zero signs and tiny values in both
//! NJ modes.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vfp_addsub";

#[test]
fn vaddfp_and_vsubfp_match_the_console() {
    assert_probe_matches(PROBE, 14);
}
