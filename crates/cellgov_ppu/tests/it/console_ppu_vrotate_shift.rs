//! CellGov's element rotates and byte and half-word shifts against the
//! `ppu_vrotate_shift` console capture.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vrotate_shift";

#[test]
fn the_rotates_and_shifts_match_the_console() {
    assert_probe_matches(PROBE, 8);
}
