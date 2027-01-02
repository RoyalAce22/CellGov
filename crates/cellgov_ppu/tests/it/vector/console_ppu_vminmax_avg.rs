//! CellGov's vector maximum, minimum and average instructions against
//! the `ppu_vminmax_avg` console capture.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vminmax_avg";

#[test]
fn the_maximum_minimum_and_average_ops_match_the_console() {
    assert_probe_matches(PROBE, 9);
}
