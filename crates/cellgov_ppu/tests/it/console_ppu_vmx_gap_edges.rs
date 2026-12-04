//! CellGov's VMX instructions against the `ppu_vmx_gap_edges` console
//! capture:
//!
//! - the shift and permute edges;
//! - the Rc = 0 float compares from a seeded CR;
//! - the VSCR after the float operations.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_vmx_gap_edges";

#[test]
fn the_vmx_gap_edges_match_the_console() {
    assert_probe_matches(PROBE, 18);
}
