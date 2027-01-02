//! CellGov's vector integer instructions against their console captures.
//!
//! `ppu_vmx_int_arith` covers arithmetic. The `ppu_vec_int_` sweeps record VSCR after each instruction.
//! The `ppu_vec_int_edge_cross_` probes clear VSCR before each pair from a 16-word edge set.

use crate::console_cases::assert_probe_matches;

const PROBES: [(&str, usize); 10] = [
    ("ppu_vec_int_arith_sweep", 2295),
    ("ppu_vec_int_cmp_logic_shift_sweep", 1170),
    ("ppu_vec_int_edge_cross_1", 2304),
    ("ppu_vec_int_edge_cross_2", 2304),
    ("ppu_vec_int_edge_cross_3", 2304),
    ("ppu_vec_int_edge_cross_4", 2304),
    ("ppu_vec_int_edge_cross_5", 2304),
    ("ppu_vec_int_edge_cross_6", 1536),
    ("ppu_vec_int_multiply_add_sweep", 972),
    ("ppu_vmx_int_arith", 356),
];

#[test]
fn every_vector_integer_case_matches_the_console_on_both_runs() {
    for (probe, count) in PROBES {
        assert_probe_matches(probe, count);
    }
}
