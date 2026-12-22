//! Checks `addc` carry and summary overflow against the `ppu_addc_xer` console capture.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_addc_xer";

#[test]
fn addc_with_ca_or_so_set_on_entry_matches_the_console() {
    assert_probe_matches(PROBE, 5);
}
