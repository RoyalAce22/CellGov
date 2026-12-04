//! CellGov's vmaddfp and vnmsubfp against the `ppu_vfp_madd_tiny`
//! console capture: sums just below 2^-126, tiny results that NJ = 1
//! replaces with zero, and denormal vA and vB operands.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vfp_madd_tiny";

#[test]
fn tiny_vmaddfp_and_vnmsubfp_results_match_the_console() {
    assert_probe_matches(PROBE, 6);
}
