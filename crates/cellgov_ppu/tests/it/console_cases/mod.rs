//! The table-driven PPU console probes: the generator that renders a
//! probe's `ppu/cases.h` from its case table, and the replay through the
//! differential harness. The case table and the capture reader live in
//! `cellgov_testkit::console_cases`.
//!
//! The generator and the replay both read a probe's case table: its
//! `cases.tsv`, or one row of its family's. The replay runs the same
//! words through `execute` from the same state and compares each
//! recorded component bit for bit.
//!
//! [PPC-Book1 p:3 s:1.5.1] An undefined value may vary between
//! executions, so the two console runs are compared with each other as
//! well as with CellGov.

mod checks;
mod family_checks;
mod render;
mod replay;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use cellgov_micro_suite::{SuiteEntry, CASES_FILE, MICRO_DIR};

pub use cellgov_testkit::console_cases::{
    capture, parse_table, probe_dir, table, Capture, Case, Run,
};
pub use render::{render, render_family};
pub use replay::{
    assert_branch_probe_matches, assert_probe_matches, cellgov_after, replay, run_with_branches,
};

/// Every family in the suite, by directory, with its cases in table
/// order.
pub fn families() -> BTreeMap<PathBuf, Vec<SuiteEntry>> {
    let dirs: BTreeSet<PathBuf> = cellgov_micro_suite::micro_suite!()
        .microtests()
        .unwrap_or_else(|e| panic!("{e}"))
        .into_iter()
        .filter(|entry| entry.row.is_some())
        .map(|entry| entry.dir)
        .collect();
    dirs.into_iter()
        .map(|dir| {
            let cases = cellgov_micro_suite::family_cases(&dir)
                .unwrap_or_else(|e| panic!("{e}"))
                .unwrap_or_else(|| panic!("{} declares no family", dir.display()));
            (dir, cases)
        })
        .collect()
}

/// The workspace path of the case table in the probe directory `dir`,
/// with `/` separators.
pub fn table_path(dir: &Path) -> String {
    let suite = cellgov_micro_suite::micro_suite!();
    let rel = dir
        .strip_prefix(suite.dir())
        .unwrap_or_else(|_| panic!("{} is outside the suite", dir.display()));
    let rel = rel.to_string_lossy().replace('\\', "/");
    format!("{MICRO_DIR}/{rel}/{CASES_FILE}")
}

/// Every table-driven probe: each of [`PROBES`], then each family case.
pub fn table_probes() -> Vec<String> {
    let mut probes: Vec<String> = PROBES.iter().map(|p| p.to_string()).collect();
    probes.extend(families().into_values().flatten().map(|case| case.id));
    probes
}

/// The table-driven probes with a directory and a `cases.tsv` of their
/// own. The code finds each family case from its family's table instead.
/// `ppu_reference_vectors` takes its table from the `cellgov_fuzz`
/// module `ppu_documented`, which replays its capture.
pub const PROBES: [&str; 119] = [
    "ppu_int_edges",
    "ppu_vmx_float_cr6",
    "ppu_vmx_float_arith",
    "ppu_vmx_int_arith",
    "ppu_vmx_loads",
    "ppu_vmx_stores",
    "ppu_vmx_permute",
    "ppu_vmx_pack",
    "ppu_vmx_dst",
    "ppu_vscr_moves",
    "ppu_vscr_rules",
    "ppu_fp_arith",
    "ppu_fp_fma",
    "ppu_fp_unary",
    "ppu_fp_loads",
    "ppu_fp_stores",
    "ppu_fpscr_ops",
    "ppu_fpscr_rules",
    "ppu_int_loads",
    "ppu_int_stores",
    "ppu_int_misaligned",
    "ppu_cr_moves",
    "ppu_spr_moves",
    "ppu_fixed_point_arith",
    "ppu_fixed_point_logic",
    "ppu_fixed_point_rotate",
    "ppu_fixed_point_trap_quiet",
    "ppu_addc_xer",
    "ppu_trap_immediate",
    "ppu_ocrf_fxm",
    "ppu_divw_quotient",
    "ppu_mulhwu_high_bit",
    "ppu_vsub_carry",
    "ppu_vminmax_avg",
    "ppu_vmul_even_odd",
    "ppu_vcmp_int_record",
    "ppu_vrotate_shift",
    "ppu_vunpack",
    "ppu_vadd_sub_sat",
    "ppu_vmul_add_sum",
    "ppu_vsum_across",
    "ppu_vpack",
    "ppu_vshift_whole",
    "ppu_vsplat_vsrab",
    "ppu_vmx_int_edges",
    "ppu_vmx_float_policy",
    "ppu_vfp_compare",
    "ppu_vfp_maxmin",
    "ppu_vfp_addsub",
    "ppu_vfp_madd",
    "ppu_vfp_madd_tiny",
    "ppu_vfp_rfi",
    "ppu_vfp_rfi_more",
    "ppu_vfp_convert",
    "ppu_vfp_convert_frac",
    "ppu_vmx_gap_edges",
    "ppu_float_edges",
    "ppu_mcrfs_ox",
    "ppu_reference_vectors",
    "ppu_branch_keeps_fpr_vr",
    "ppu_cond_branch_forms",
    "ppu_add_subtract_sweep",
    "ppu_multiply_divide_sweep",
    "ppu_int_compare_sweep",
    "ppu_logical_extend_sweep",
    "ppu_rotate_immediate_sweep",
    "ppu_rotate_register_sweep",
    "ppu_shift_sweep",
    "ppu_fp_double_arith_sweep",
    "ppu_fp_single_arith_sweep",
    "ppu_fp_compare_sweep",
    "ppu_fp_unary_select_sweep",
    "ppu_fp_madd_double_sweep",
    "ppu_fp_nmadd_double_sweep",
    "ppu_fp_madd_single_sweep",
    "ppu_fp_nmadd_single_sweep",
    "ppu_vec_int_arith_sweep",
    "ppu_vec_int_cmp_logic_shift_sweep",
    "ppu_vec_int_multiply_add_sweep",
    "ppu_vec_float_sweep",
    "ppu_vec_permute_sweep",
    "ppu_vec_load_store_sweep",
    "ppu_eqv_orc_zero_record",
    "ppu_fp_record_cr1_copy",
    "ppu_fp_compare_specials",
    "ppu_fp_convert_cr1_tiny",
    "ppu_fp_load_offsets_modes",
    "ppu_fp_store_offsets_modes",
    "ppu_int_arith_edge_cross_1",
    "ppu_int_arith_edge_cross_2",
    "ppu_int_arith_edge_cross_3",
    "ppu_int_arith_edge_cross_4",
    "ppu_int_compare_edge_cross",
    "ppu_rotate_edge_cross_1",
    "ppu_rotate_edge_cross_2",
    "ppu_rotate_edge_cross_3",
    "ppu_rotate_edge_cross_4",
    "ppu_rotate_edge_cross_5",
    "ppu_shift_edge_cross_1",
    "ppu_shift_edge_cross_2",
    "ppu_vec_int_edge_cross_1",
    "ppu_vec_int_edge_cross_2",
    "ppu_vec_int_edge_cross_3",
    "ppu_vec_int_edge_cross_4",
    "ppu_vec_int_edge_cross_5",
    "ppu_vec_int_edge_cross_6",
    "ppu_logical_edge_cross_1",
    "ppu_logical_edge_cross_2",
    "ppu_fp_arith_edge_cross_1",
    "ppu_fp_arith_edge_cross_2",
    "ppu_fp_arith_edge_cross_3",
    "ppu_fp_arith_edge_cross_4",
    "ppu_fp_arith_edge_cross_5",
    "ppu_fp_arith_edge_cross_6",
    "ppu_fp_arith_edge_cross_7",
    "ppu_fp_compare_edge_cross",
    "ppu_fp_convert_edge_cross",
    "ppu_fp_load_edge_cross",
    "ppu_fp_store_edge_cross",
];
