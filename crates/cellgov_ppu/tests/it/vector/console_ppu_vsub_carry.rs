//! CellGov's `vaddcuw`, `vsububm`, `vsubuhm`, `vsubuwm` and `vsubcuw`
//! against the `ppu_vsub_carry` console capture.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vsub_carry";

#[test]
fn the_carry_and_modulo_subtract_ops_match_the_console() {
    assert_probe_matches(PROBE, 6);
}
