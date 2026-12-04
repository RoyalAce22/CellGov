//! CellGov's `mcrfs` against the `ppu_mcrfs_ox` console capture: what it
//! copies from FPSCR field 0 when OX is set, however OX was set.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_mcrfs_ox";

#[test]
fn mcrfs_of_field_0_matches_the_console() {
    assert_probe_matches(PROBE, 18);
}
