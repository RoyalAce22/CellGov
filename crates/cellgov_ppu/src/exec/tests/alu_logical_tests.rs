//! Logical ops, count-leading-zeros, and sign extension with Rc CR0 recording.

use super::*;

#[test]
fn ori_zero_is_move() {
    let mut s = PpuState::new();
    s.set_gpr(5, 0xCAFE);
    exec_no_mem(
        &PpuInstruction::Ori {
            ra: 3,
            rs: 5,
            imm: 0,
        },
        &mut s,
    );
    assert_eq!(s.gpr[3], 0xCAFE);
}

#[test]
fn extsw_sign_extends_low_32_bits() {
    let mut s = PpuState::new();
    s.set_gpr(3, 0x0000_0000_8000_0000);
    exec_no_mem(
        &PpuInstruction::Extsw {
            ra: 4,
            rs: 3,
            rc: false,
        },
        &mut s,
    );
    assert_eq!(s.gpr[4], 0xFFFF_FFFF_8000_0000);
}

#[test]
fn cntlzd_counts_64_for_zero() {
    let mut s = PpuState::new();
    s.set_gpr(5, 0);
    exec_no_mem(
        &PpuInstruction::Cntlzd {
            ra: 3,
            rs: 5,
            rc: false,
        },
        &mut s,
    );
    assert_eq!(s.gpr[3], 64);
}

#[test]
fn cntlzd_high_bit_set_returns_zero() {
    let mut s = PpuState::new();
    s.set_gpr(5, 1u64 << 63);
    exec_no_mem(
        &PpuInstruction::Cntlzd {
            ra: 3,
            rs: 5,
            rc: false,
        },
        &mut s,
    );
    assert_eq!(s.gpr[3], 0);
}

#[test]
fn orc_is_or_with_complement_rb() {
    let mut s = PpuState::new();
    s.set_gpr(4, 0x00FF_0000);
    s.set_gpr(5, 0x0000_00FF);
    exec_no_mem(
        &PpuInstruction::Orc {
            ra: 3,
            rs: 4,
            rb: 5,
            rc: false,
        },
        &mut s,
    );
    // orc is 32-bit, result sign-extended to 64 bits on this operand.
    assert_eq!(s.gpr[3], 0xFFFF_FFFF_FFFF_FF00);
}

#[test]
fn andi_dot_propagates_xer_so_into_cr0() {
    // andi. routes through set_cr0_from_result, which OR-in's SO.
    // Hand-rolled CR0 construction that ignores XER[SO] would
    // produce a CR0 with the SO bit always zero.
    let mut s = PpuState::new();
    s.set_gpr(3, 0xFF);
    s.set_xer_ov(true);
    exec_no_mem(
        &PpuInstruction::AndiDot {
            ra: 4,
            rs: 3,
            imm: 0x0F,
        },
        &mut s,
    );
    assert_eq!(s.gpr[4], 0x0F);
    // GT (positive non-zero) + SO: 0b0100 | 0b0001 = 0b0101.
    assert_eq!(s.cr_field(0), 0b0101);
}
