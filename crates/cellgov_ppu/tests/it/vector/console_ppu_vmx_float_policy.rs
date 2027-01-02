//! CellGov's vaddfp and vmaddfp against the `ppu_vmx_float_policy`
//! console capture: rounding to nearest and the NJ underflow boundary.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vmx_float_policy";

#[test]
fn vaddfp_and_vmaddfp_match_the_console_in_both_nj_modes() {
    assert_probe_matches(PROBE, 36);
}
