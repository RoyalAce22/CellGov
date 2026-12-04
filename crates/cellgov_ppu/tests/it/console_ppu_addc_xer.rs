//! CellGov's `addc` against the `ppu_addc_xer` console capture: CA set
//! on entry is ignored, and SO set on entry stays set and reaches CR0.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_addc_xer";

#[test]
fn addc_with_ca_or_so_set_on_entry_matches_the_console() {
    assert_probe_matches(PROBE, 5);
}
