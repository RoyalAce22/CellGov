//! CellGov's eight even and odd vector multiplies against the
//! `ppu_vmul_even_odd` console capture.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vmul_even_odd";

#[test]
fn the_even_and_odd_multiplies_match_the_console() {
    assert_probe_matches(PROBE, 8);
}
