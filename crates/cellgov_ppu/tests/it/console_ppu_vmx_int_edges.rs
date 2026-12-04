//! CellGov's vector integer families on one edge table against the
//! `ppu_vmx_int_edges` console capture: vD, the VSCR each saturating
//! case leaves, and CR after each recording compare.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vmx_int_edges";

#[test]
fn every_integer_family_matches_the_console_on_the_edge_table() {
    assert_probe_matches(PROBE, 86);
}
