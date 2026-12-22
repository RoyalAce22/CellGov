//! Replays scalar floating-point console captures through the differential harness.
//! `ppu_fp_arith`, `ppu_fp_fma`, and `ppu_fp_unary` cover operand classes, rounding modes, exception enables, and record forms.
//! `ppu_fp_loads`, `ppu_fp_stores`, `ppu_fpscr_ops`, and `ppu_fpscr_rules` cover memory operations and FPSCR.
//! The `_sweep` and `_edge_cross` captures start with a cleared FPSCR.
//! Targeted captures include `ppu_fp_record_cr1_copy`, `ppu_fp_compare_specials`, `ppu_fp_convert_cr1_tiny`,
//! `ppu_fp_load_offsets_modes`, and `ppu_fp_store_offsets_modes`.

use crate::console_cases::assert_probe_matches;

/// Each probe and its case count, sorted by probe name.
const PROBES: [(&str, usize); 31] = [
    ("ppu_fp_arith", 266),
    ("ppu_fp_arith_edge_cross_1", 2000),
    ("ppu_fp_arith_edge_cross_2", 2000),
    ("ppu_fp_arith_edge_cross_3", 2000),
    ("ppu_fp_arith_edge_cross_4", 2160),
    ("ppu_fp_arith_edge_cross_5", 2000),
    ("ppu_fp_arith_edge_cross_6", 2000),
    ("ppu_fp_arith_edge_cross_7", 1600),
    ("ppu_fp_compare_edge_cross", 1312),
    ("ppu_fp_compare_specials", 168),
    ("ppu_fp_compare_sweep", 2116),
    ("ppu_fp_convert_cr1_tiny", 60),
    ("ppu_fp_convert_edge_cross", 336),
    ("ppu_fp_double_arith_sweep", 2116),
    ("ppu_fp_fma", 360),
    ("ppu_fp_load_edge_cross", 56),
    ("ppu_fp_load_offsets_modes", 88),
    ("ppu_fp_loads", 98),
    ("ppu_fp_madd_double_sweep", 2000),
    ("ppu_fp_madd_single_sweep", 2000),
    ("ppu_fp_nmadd_double_sweep", 2000),
    ("ppu_fp_nmadd_single_sweep", 2000),
    ("ppu_fp_record_cr1_copy", 60),
    ("ppu_fp_single_arith_sweep", 2116),
    ("ppu_fp_store_edge_cross", 64),
    ("ppu_fp_store_offsets_modes", 132),
    ("ppu_fp_stores", 131),
    ("ppu_fp_unary", 334),
    ("ppu_fp_unary_select_sweep", 1552),
    ("ppu_fpscr_ops", 147),
    ("ppu_fpscr_rules", 12),
];

#[test]
fn every_scalar_floating_point_case_matches_the_console_on_both_runs() {
    for (probe, count) in PROBES {
        assert_probe_matches(probe, count);
    }
}
