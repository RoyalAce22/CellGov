//! CellGov's vector integer instructions against their console captures.
//!
//! The `ppu_vmx_int_arith` capture runs the adds, subtracts, averages,
//! maximums, minimums, multiplies and sums. The three `ppu_vec_int_`
//! sweeps run the arithmetic, the compares, logicals, rotates and shifts,
//! and the multiply-add and multiply-sum forms over twelve words: nine
//! edges of the element widths and three other words. Three VRs pack the
//! twelve words, four to a VR. The first operand repeats one word in each
//! word of the VR or, outside the multiply-add and multiply-sum forms, is
//! one of the three packed VRs. Each other operand is one of the three
//! packed VRs. VSCR is recorded after each instruction.

use crate::console_cases::assert_probe_matches;

/// Each probe and its case count, sorted by probe name.
const PROBES: [(&str, usize); 4] = [
    ("ppu_vec_int_arith_sweep", 2295),
    ("ppu_vec_int_cmp_logic_shift_sweep", 1170),
    ("ppu_vec_int_multiply_add_sweep", 972),
    ("ppu_vmx_int_arith", 356),
];

#[test]
fn every_vector_integer_case_matches_the_console_on_both_runs() {
    for (probe, count) in PROBES {
        assert_probe_matches(probe, count);
    }
}
