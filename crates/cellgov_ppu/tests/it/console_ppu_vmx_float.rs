//! CellGov's vector floating-point arithmetic, compares, conversions,
//! rounds and estimates against the `ppu_vmx_float_arith` and
//! `ppu_vec_float_sweep` captures, and its record compares against the
//! `ppu_vmx_float_cr6` capture.

use crate::console_cases::assert_probe_matches;

/// Each probe and its case count, sorted by probe name.
const PROBES: [(&str, usize); 2] = [("ppu_vec_float_sweep", 1240), ("ppu_vmx_float_arith", 570)];

#[test]
fn every_vector_float_case_matches_the_console_on_both_runs() {
    for (probe, count) in PROBES {
        assert_probe_matches(probe, count);
    }
}

#[test]
fn every_vector_float_record_compare_sets_the_console_cr6_on_both_runs() {
    assert_probe_matches("ppu_vmx_float_cr6", 24);
}
