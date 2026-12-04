//! `fdiv`, `fdivs`, `fsqrt` and `fsqrts` held to the
//! `ppu_fp_divsqrt_modes` capture from the reference console. Each case
//! runs the probe's one instruction on the probe's operands, from the
//! probe's FPSCR, and compares FRT and the FPSCR with the words the
//! console stored.

use super::fp_status_console_tests::{check_fp_probe, Fp};
use crate::instruction::ops::{Fp59Op, Fp63Op};

/// The `ppu_fp_divsqrt_modes` operation numbers.
fn divsqrt_op(op: u32) -> Fp {
    match op {
        4 => Fp::D(Fp63Op::Fdiv),
        5 => Fp::D(Fp63Op::Fsqrt),
        13 => Fp::S(Fp59Op::Fdivs),
        14 => Fp::S(Fp59Op::Fsqrts),
        op => panic!("ppu_fp_divsqrt_modes names no operation {op}"),
    }
}

/// The `ppu_fp_divsqrt_single_bits` operation numbers.
fn single_bits_op(op: u32) -> Fp {
    match op {
        13 => Fp::S(Fp59Op::Fdivs),
        14 => Fp::S(Fp59Op::Fsqrts),
        op => panic!("ppu_fp_divsqrt_single_bits names no operation {op}"),
    }
}

/// The `ppu_fp_sqrts_exact_tie` operation numbers.
fn exact_tie_op(op: u32) -> Fp {
    match op {
        5 => Fp::D(Fp63Op::Fsqrt),
        14 => Fp::S(Fp59Op::Fsqrts),
        op => panic!("ppu_fp_sqrts_exact_tie names no operation {op}"),
    }
}

#[test]
fn every_divide_and_square_root_case_matches_the_console() {
    check_fp_probe("ppu_fp_divsqrt_modes", 85, divsqrt_op);
}

/// The `ppu_fp_divsqrt_single_bits` capture: fdivs and fsqrts round the
/// exact result of the full operands once. The operands are doubles
/// inside the single exponent range, with fraction bits below single
/// precision.
#[test]
fn every_single_divide_and_root_of_a_wide_operand_matches_the_console() {
    check_fp_probe("ppu_fp_divsqrt_single_bits", 31, single_bits_op);
}

/// The `ppu_fp_sqrts_exact_tie` capture: fsqrts of the double
/// (2^24 + 1)^2 rounds an exact root that lies halfway between two
/// singles, in each mode, and fsqrt gives the exact root.
#[test]
fn a_single_root_that_is_an_exact_tie_matches_the_console() {
    check_fp_probe("ppu_fp_sqrts_exact_tie", 5, exact_tie_op);
}
