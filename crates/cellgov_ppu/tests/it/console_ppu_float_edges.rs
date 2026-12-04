//! CellGov's scalar floating point against the `ppu_float_edges` console
//! capture: each arithmetic, multiply-add, divide, square-root and
//! conversion op in every rounding mode, each FPRF class and VX cause,
//! sticky exception bits, the record forms' CR1, `mcrfs` and `stfs`.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_float_edges";

#[test]
fn every_float_edge_matches_the_console() {
    assert_probe_matches(PROBE, 120);
}
