//! CellGov's fixed-point instructions against the fixed-point console
//! captures, case by case through the differential harness: the
//! arithmetic, the logic and compares, the rotates and shifts, the
//! traps on conditions that do not hold, the seven family sweeps
//! (add and subtract, multiply and divide, compare, logical and sign
//! extension, rotate by an immediate, rotate by a register, shift), and
//! the edge-cross probes (each arithmetic, compare, logical, rotate and
//! shift form over a 16-value edge set from a cleared CR and XER).

use crate::console_cases::assert_probe_matches;

/// Each probe and its case count, sorted by probe name.
const PROBES: [(&str, usize); 26] = [
    ("ppu_add_subtract_sweep", 1666),
    ("ppu_eqv_orc_zero_record", 64),
    ("ppu_fixed_point_arith", 1426),
    ("ppu_fixed_point_logic", 920),
    ("ppu_fixed_point_rotate", 1346),
    ("ppu_fixed_point_trap_quiet", 122),
    ("ppu_int_arith_edge_cross_1", 2147),
    ("ppu_int_arith_edge_cross_2", 2259),
    ("ppu_int_arith_edge_cross_3", 2071),
    ("ppu_int_arith_edge_cross_4", 1526),
    ("ppu_int_compare_edge_cross", 1384),
    ("ppu_int_compare_sweep", 1392),
    ("ppu_logical_edge_cross_1", 2212),
    ("ppu_logical_edge_cross_2", 2161),
    ("ppu_logical_extend_sweep", 1818),
    ("ppu_multiply_divide_sweep", 1530),
    ("ppu_rotate_edge_cross_1", 2272),
    ("ppu_rotate_edge_cross_2", 1841),
    ("ppu_rotate_edge_cross_3", 2299),
    ("ppu_rotate_edge_cross_4", 2300),
    ("ppu_rotate_edge_cross_5", 576),
    ("ppu_rotate_immediate_sweep", 1872),
    ("ppu_rotate_register_sweep", 1404),
    ("ppu_shift_edge_cross_1", 2138),
    ("ppu_shift_edge_cross_2", 994),
    ("ppu_shift_sweep", 1242),
];

#[test]
fn every_fixed_point_case_matches_the_console_on_both_runs() {
    for (probe, count) in PROBES {
        assert_probe_matches(probe, count);
    }
}
