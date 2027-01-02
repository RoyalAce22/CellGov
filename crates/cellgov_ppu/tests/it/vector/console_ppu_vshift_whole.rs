//! CellGov's whole-register vector shifts against the
//! `ppu_vshift_whole` console capture.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vshift_whole";

#[test]
fn the_whole_register_shifts_match_the_console() {
    assert_probe_matches(PROBE, 11);
}
