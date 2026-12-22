//! `fadd`, `fsub` and `fmul`, double and single, held to the FRT and
//! FPSCR words of the `ppu_fp_addmul_modes` and `ppu_fp_addmul_edges`
//! console captures.

use super::fp_status_console_tests::{check_fp_probe, Fp};
use crate::instruction::ops::{Fp59Op, Fp63Op};

/// The operation numbers of the `ppu_fp_addmul_modes` and
/// `ppu_fp_addmul_edges` probes.
fn addmul_op(op: u32) -> Fp {
    match op {
        1 => Fp::D(Fp63Op::Fadd),
        2 => Fp::D(Fp63Op::Fsub),
        3 => Fp::D(Fp63Op::Fmul),
        10 => Fp::S(Fp59Op::Fadds),
        11 => Fp::S(Fp59Op::Fsubs),
        12 => Fp::S(Fp59Op::Fmuls),
        op => panic!("ppu_fp_addmul_modes names no operation {op}"),
    }
}

#[test]
fn every_add_subtract_and_multiply_case_matches_the_console() {
    check_fp_probe("ppu_fp_addmul_modes", 97, addmul_op);
}

#[test]
fn every_operand_class_edge_case_matches_the_console() {
    // The `ppu_fp_addmul_edges` capture: NaN, infinity, zero and denormal
    // operands, sticky-only sums and out-of-range single operands.
    check_fp_probe("ppu_fp_addmul_edges", 63, addmul_op);
}
