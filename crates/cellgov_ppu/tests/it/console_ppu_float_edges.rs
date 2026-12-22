//! Checks scalar floating-point results, exceptions, and status fields against `ppu_float_edges`.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_float_edges";

#[test]
fn every_float_edge_matches_the_console() {
    assert_probe_matches(PROBE, 120);
}
