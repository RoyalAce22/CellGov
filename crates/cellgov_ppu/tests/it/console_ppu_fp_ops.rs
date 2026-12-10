//! CellGov's scalar floating point against the scalar floating-point
//! console captures.
//!
//! The `ppu_fp_arith`, `ppu_fp_fma` and `ppu_fp_unary` captures run each
//! instruction:
//!
//! - on each operand class;
//! - in each rounding mode;
//! - with each exception raised, its enable bit clear and set;
//! - in its record form.
//!
//! The `ppu_fp_loads` and `ppu_fp_stores` captures move a datum of each
//! class through each address form. The `ppu_fpscr_ops` and
//! `ppu_fpscr_rules` captures run the FPSCR moves and the FPSCR's own
//! rules. The eight `_sweep` captures run each instruction family over
//! every ordered pair or triple of an operand set that holds each value
//! class, in round to nearest from a cleared FPSCR. The
//! `ppu_fp_record_cr1_copy` capture runs the arithmetic record forms
//! into each exception state of CR field 1 that a cleared FPSCR lets
//! them reach: FX alone, FX with OX, and FX with VX. The
//! `ppu_fp_compare_specials` capture runs the compares on denormal and
//! signaling-NaN operands, with VE set, and from sticky FPSCR states.
//! The `ppu_fp_convert_cr1_tiny` capture runs the conversion record forms
//! into each state of CR field 1 that they reach, enabled exceptions
//! included. It also runs frsp on results in the single denormal range.
//! The `ppu_fp_load_offsets_modes` capture runs the double loads at a
//! word-aligned address that is not doubleword-aligned, and every load
//! form under an FPSCR that is not clear on entry. The
//! `ppu_fp_store_offsets_modes` capture does the same for the stores, and
//! runs the single stores on NaNs whose payload reaches the dropped bits.
//! The `_edge_cross` captures start each case from a cleared CR and
//! FPSCR: the arithmetic, compare and conversion forms run over a
//! 20-value edge set of doubles and of floats, and the loads and stores
//! move one datum through each address form at each word alignment.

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
