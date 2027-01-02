//! CellGov's recording integer vector compares against the
//! `ppu_vcmp_int_record` console capture: vD and every CR field.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vcmp_int_record";

#[test]
fn the_recording_integer_compares_match_the_console() {
    assert_probe_matches(PROBE, 27);
}
