//! CellGov's `mulhwu` against the `ppu_mulhwu_high_bit` console capture: a
//! result with bit 32 set, in the plain and record forms.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_mulhwu_high_bit";

#[test]
fn mulhwu_with_bit_32_set_matches_the_console() {
    assert_probe_matches(PROBE, 2);
}
