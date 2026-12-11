//! Quickening pass: rewrite a single decoded instruction into a
//! specialized variant when an idiom is recognized. Pure function;
//! the shadow's `quicken` method walks slots and applies this in
//! place.
//!
//! The idioms are the ones that instruction profiling data showed above
//! a 0.5% frequency.
//!
//! [Brunthaler2010 p:2 s:2] in-place specialization of decoded instructions.
//! [Brunthaler2010 p:3 s:3.2] argument-pattern unfoldings.

use crate::instruction::PpuInstruction;

/// Rewrite one decoded instruction into a specialized variant, or
/// `None` if no rule applies.
pub(super) fn quicken_insn(insn: PpuInstruction) -> Option<PpuInstruction> {
    match insn {
        // addi rT, 0, imm => Li
        // [PPC-Book1 p:162 s:B.9 Load Immediate] li Rx,value == addi Rx,0,value.
        PpuInstruction::Addi { rt, ra: 0, imm } => Some(PpuInstruction::Li { rt, imm }),
        // or rA, rS, rS => Mr (only when Rc=0 and ra != rs).
        // [PPC-Book1 p:163 s:B.9 Move Register] mr Rx,Ry == or Rx,Ry,Ry.
        // [CBE-Handbook p:316 s:Table 10-7] or N,N,N where N in {1,2,3,28..31}
        // are PPE thread-priority / dispatch-stall nops, not register copies.
        //
        // The ra==rs case is the CBE PPE thread-priority and dispatch-stall
        // hint family: `or 1,1,1` / `or 2,2,2` / `or 3,3,3` are cctpl /
        // cctpm / cctph; `or 28..31, ...` are db8cyc / db10cyc / db12cyc /
        // db16cyc. Quickening these to `Mr { ra: N, rs: N }` would erase the
        // architectural side effect; leaving them as raw `Or` keeps the
        // information visible to any later analysis pass that wants to
        // recognize them. Compiler-emitted register copies always have
        // ra != rs, so the guard does not regress the common case.
        PpuInstruction::Or {
            ra,
            rs,
            rb,
            rc: false,
        } if rs == rb && ra != rs => Some(PpuInstruction::Mr { ra, rs }),
        // rlwinm rA, rS, sh, 0, 31-sh => Slwi (only when sh != 0).
        // [PPC-Book1 p:160 s:B.7.2 Table 10] slwi ra,rs,n (n<32) == rlwinm ra,rs,n,0,31-n.
        //
        // The sh=0 case is `rlwinm rA, rS, 0, 0, 31` -- a 32-bit zero-extend,
        // not a left shift. It is canonically Clrlwi { n: 0 }, which the
        // arm below handles. Mirrors the sh != 0 guard on Srwi / Sldi / Srdi.
        PpuInstruction::Rlwinm {
            ra,
            rs,
            sh,
            mb,
            me,
            rc: false,
        } if sh != 0 && mb == 0 && me == 31 - sh => Some(PpuInstruction::Slwi { ra, rs, n: sh }),
        // rlwinm rA, rS, 32-n, n, 31 => Srwi
        // [PPC-Book1 p:160 s:B.7.2 Table 10] srwi ra,rs,n (n<32) == rlwinm ra,rs,32-n,n,31.
        PpuInstruction::Rlwinm {
            ra,
            rs,
            sh,
            mb,
            me,
            rc: false,
        } if me == 31 && sh != 0 && mb == (32 - sh) => Some(PpuInstruction::Srwi { ra, rs, n: mb }),
        // rlwinm rA, rS, 0, n, 31 => Clrlwi
        // [PPC-Book1 p:160 s:B.7.2 Table 10] clrlwi ra,rs,n (n<32) == rlwinm ra,rs,0,n,31.
        PpuInstruction::Rlwinm {
            ra,
            rs,
            sh,
            mb,
            me,
            rc: false,
        } if sh == 0 && me == 31 => Some(PpuInstruction::Clrlwi { ra, rs, n: mb }),
        // Any other rlwinm with MB <= ME => RlwinmMask, with the mask built here.
        // A wrapping mask (MB > ME) keeps rotated bits in the high word, so
        // that rlwinm stays generic.
        // [PPC-Book1 p:160 s:B.7.2 Table 10] rotlwi, clrrwi, extrwi and
        // extlwi are rlwinm with MB <= ME.
        PpuInstruction::Rlwinm {
            ra,
            rs,
            sh,
            mb,
            me,
            rc: false,
        } if mb <= me => Some(PpuInstruction::RlwinmMask {
            ra,
            rs,
            sh,
            mb,
            me,
            mask: (u32::MAX >> mb) & (u32::MAX << (31 - me)),
        }),
        // ori 0, 0, 0 => Nop
        // [PPC-Book1 p:162 s:B.9 No-op] preferred no-op form is ori 0,0,0.
        // [PPC-Book1 p:66 s:3.3.11] other forms that alter no state may
        // affect performance. `ori rN,rN,0` waits for rN, so it stays raw.
        PpuInstruction::Ori {
            ra: 0,
            rs: 0,
            imm: 0,
        } => Some(PpuInstruction::Nop),
        // cmpwi crF, rA, 0 => CmpwZero
        PpuInstruction::Cmpwi { bf, ra, imm: 0 } => Some(PpuInstruction::CmpwZero { bf, ra }),
        // cmpdi crF, rA, 0 => CmpdZero
        // [PPC-Book1 p:157 s:B.5 Table 6] cmpdi bf,ra,si == cmpi bf,1,ra,si.
        PpuInstruction::Cmpdi { bf, ra, imm: 0 } => Some(PpuInstruction::CmpdZero { bf, ra }),
        // rldicl rA, rS, 0, n => Clrldi
        // [PPC-Book1 p:160 s:B.7.1 Table 9] clrldi ra,rs,n (n<64) == rldicl ra,rs,0,n.
        PpuInstruction::Rldicl {
            ra,
            rs,
            sh: 0,
            mb,
            rc: false,
        } => Some(PpuInstruction::Clrldi { ra, rs, n: mb }),
        // rldicr rA, rS, n, 63-n => Sldi
        // [PPC-Book1 p:159 s:B.7.1 Table 9] sldi ra,rs,n (n<64) == rldicr ra,rs,n,63-n.
        PpuInstruction::Rldicr {
            ra,
            rs,
            sh,
            me,
            rc: false,
        } if sh != 0 && me == 63 - sh => Some(PpuInstruction::Sldi { ra, rs, n: sh }),
        // rldicl rA, rS, 64-n, n => Srdi
        // [PPC-Book1 p:160 s:B.7.1 Table 9] srdi ra,rs,n (n<64) == rldicl ra,rs,64-n,n.
        PpuInstruction::Rldicl {
            ra,
            rs,
            sh,
            mb,
            rc: false,
        } if sh != 0 && mb == 64 - sh => Some(PpuInstruction::Srdi { ra, rs, n: mb }),
        // addis rT, 0, imm => Lis. With RA = 0 the base is a literal 0.
        // [PPC-Book1 p:162 s:B.9 Load Immediate] lis Rx,value == addis Rx,0,value.
        // [PPC-Book1 p:51 s:3.3.8] addis: RT <- (RA|0) + (SI || 0x0000).
        PpuInstruction::Addis { rt, ra: 0, imm } => Some(PpuInstruction::Lis { rt, imm }),
        // bc with AA = 0 and LK = 0 => Bdnz, BcTrue or BcFalse by BO class.
        // A bc with AA = 1 or LK = 1 stays generic. LK writes LR whether or
        // not the branch is taken.
        PpuInstruction::Bc {
            bo,
            bi,
            offset,
            aa: false,
            link: false,
        } => quicken_bc(bo, bi, offset),
        // bclr with BO 1z1zz and LK = 0 => Blr
        // [PPC-Book1 p:152 s:B.2.2] blr == bclr 20,0: branch unconditionally.
        // [PPC-Book1 p:20 s:2.4.1] the "z" bits are ignored, so every 1z1zz
        // encoding branches always.
        PpuInstruction::Bclr {
            bo,
            bi,
            link: false,
        } if bo & 0b10100 == 0b10100 => Some(PpuInstruction::Blr { bo, bi }),
        _ => None,
    }
}

/// The quickened form of a `bc` with AA = 0 and LK = 0, by BO class.
///
/// [PPC-Book1 p:20 s:2.4.1] BO encodings: 001at branches if the CR bit
/// is 0, 011at if it is 1, and 1a00t decrements CTR and branches if
/// CTR != 0. The "a" and "t" bits do not change whether the branch is
/// taken.
///
/// The form keeps the original BO. These classes stay generic and give
/// `None`:
///
/// - the forms that test CTR and a CR bit together
/// - `bdz`
/// - the unconditional `bc`
fn quicken_bc(bo: u8, bi: u8, offset: i16) -> Option<PpuInstruction> {
    if bo & 0b11100 == 0b01100 {
        return Some(PpuInstruction::BcTrue { bo, bi, offset });
    }
    if bo & 0b11100 == 0b00100 {
        return Some(PpuInstruction::BcFalse { bo, bi, offset });
    }
    if bo & 0b10110 == 0b10000 {
        return Some(PpuInstruction::Bdnz { bo, bi, offset });
    }
    None
}

#[cfg(test)]
#[path = "tests/quicken_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/quicken_proptests.rs"]
mod proptests;

#[cfg(test)]
#[path = "tests/quicken_lis_tests.rs"]
mod lis_tests;

#[cfg(test)]
#[path = "tests/quicken_cmpd_tests.rs"]
mod cmpd_tests;

#[cfg(test)]
#[path = "tests/quicken_branch_tests.rs"]
mod branch_tests;

#[cfg(test)]
#[path = "tests/quicken_rotate_tests.rs"]
mod rotate_tests;
