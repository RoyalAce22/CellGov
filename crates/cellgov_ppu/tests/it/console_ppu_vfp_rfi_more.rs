//! CellGov's vrfin, vrfiz, vrfip and vrfim against the `ppu_vfp_rfi_more`
//! console capture: quiet and signalling NaNs, zeros and integers in both
//! NJ modes, with VSCR read back after each op.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vfp_rfi_more";

#[test]
fn the_round_to_integer_ops_match_the_console_on_nans_and_zeros() {
    assert_probe_matches(PROBE, 16);
}
