//! CellGov's `divw` against the `ppu_divw_quotient` console capture: the
//! quotient's high word stays zero for every sign class, and CR0 compares
//! the zero-extended quotient.

use crate::console_cases::assert_probe_matches;

const PROBE: &str = "ppu_divw_quotient";

#[test]
fn divw_over_the_sign_classes_matches_the_console() {
    assert_probe_matches(PROBE, 6);
}
