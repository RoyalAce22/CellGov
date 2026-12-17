//! Arithmetic, logical, shift, rotate, compare, CR/SPR-move dispatch.
//! Every arm here is a pure register-to-register or register-to-CR
//! operation; nothing in this module touches memory or emits effects.

use cellgov_ps3_abi::hw::ppu::PPU_USER_MSR;
use cellgov_ps3_abi::hw::ppu_spr::{PS3_PROCESS_SPRG3, XER_IMPLEMENTED_BITS};

use crate::exec::{ExecuteVerdict, PpuFault};
use crate::instruction::PpuInstruction;
use crate::state::{cmp_cr_field, PpuState};

/// The carrying arms here and the OE arms of add, subtract-from and negate
/// take their bit from a 64-bit sum, which is correct in 64-bit mode only.
///
/// [PPC-Book1 p:51 s:3.3.8] CA is the carry out of bit 0 in 64-bit mode and out of bit 32 in 32-bit mode; add and subtract OV is mode-dependent the same way.
const _: () = assert!(
    PPU_USER_MSR.sf,
    "the carrying arms implement 64-bit mode only"
);

pub(crate) fn execute(insn: &PpuInstruction, state: &mut PpuState) -> ExecuteVerdict {
    match *insn {
        // Integer arithmetic / logical
        // [PPC-Book1 p:51 s:3.3.8] addi: RT <- (RA|0) + EXTS(SI); RA=0 selects literal zero, else GPR(RA).
        PpuInstruction::Addi { rt, ra, imm } => {
            let base = if ra == 0 { 0 } else { state.gpr[ra as usize] };
            state.set_gpr(rt as usize, base.wrapping_add(imm as i64 as u64));
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:51 s:3.3.8] addis: RT <- (RA|0) + (SI << 16); D-form add immediate shifted.
        PpuInstruction::Addis { rt, ra, imm } => {
            let base = if ra == 0 { 0 } else { state.gpr[ra as usize] };
            state.set_gpr(rt as usize, base.wrapping_add((imm as i64 as u64) << 16));
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:53 s:3.3.8] subfic: RT <- ~(RA) + EXTS(SI) + 1; sets CA from carry.
        PpuInstruction::Subfic { rt, ra, imm } => {
            let a = state.gpr[ra as usize];
            let b = imm as i64 as u64;
            let (result, borrow) = b.overflowing_sub(a);
            state.set_gpr(rt as usize, result);
            state.set_xer_ca(!borrow);
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:56 s:3.3.8] mulli: signed (RA) * EXTS(SI), low 64 bits placed in RT.
        PpuInstruction::Mulli { rt, ra, imm } => {
            let a = state.gpr[ra as usize] as i64;
            let b = imm as i64;
            state.set_gpr(rt as usize, a.wrapping_mul(b) as u64);
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:51 s:3.3.8] addic: RT <- (RA) + EXTS(SI); always sets CA from carry-out.
        PpuInstruction::Addic { rt, ra, imm } => {
            let a = state.gpr[ra as usize];
            let b = imm as i64 as u64;
            let (result, carry) = a.overflowing_add(b);
            state.set_gpr(rt as usize, result);
            state.set_xer_ca(carry);
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:51 s:3.3.8] addic.: addic with implicit Rc=1 updating CR0 from result.
        PpuInstruction::AddicDot { rt, ra, imm } => {
            // Same arithmetic as Addic; ISA exposes the dot form as
            // primary 13 with implicit Rc=1 (CR0 always updated).
            let a = state.gpr[ra as usize];
            let b = imm as i64 as u64;
            let (result, carry) = a.overflowing_add(b);
            state.set_xer_ca(carry);
            retire(state, rt, result, None, true)
        }
        // [PPC-Book1 p:52 s:3.3.8] add: RT <- (RA) + (RB); OE sets SO/OV, Rc updates CR0.
        PpuInstruction::Add { rt, ra, rb, oe, rc } => {
            let a = state.gpr[ra as usize];
            let b = state.gpr[rb as usize];
            let result = a.wrapping_add(b);
            let ov = oe.then_some(((a ^ result) & (b ^ result)) as i64 >> 63 != 0);
            retire(state, rt, result, ov, rc)
        }
        // [PPC-Book1 p:52 s:3.3.8] subf: RT <- ~(RA) + (RB) + 1, i.e. (RB) - (RA).
        PpuInstruction::Subf { rt, ra, rb, oe, rc } => {
            let a = state.gpr[ra as usize];
            let b = state.gpr[rb as usize];
            let result = b.wrapping_sub(a);
            let ov = oe.then_some(((b ^ a) & (b ^ result)) as i64 >> 63 != 0);
            retire(state, rt, result, ov, rc)
        }
        // [PPC-Book1 p:53 s:3.3.8] subfc: subtract from carrying; sets CA from borrow-out.
        PpuInstruction::Subfc { rt, ra, rb, oe, rc } => {
            let a = state.gpr[ra as usize];
            let b = state.gpr[rb as usize];
            let (result, borrow) = b.overflowing_sub(a);
            state.set_xer_ca(!borrow);
            let ov = oe.then_some(((b ^ a) & (b ^ result)) as i64 >> 63 != 0);
            retire(state, rt, result, ov, rc)
        }
        // [PPC-Book1 p:53 s:3.3.8] addc: (RA) + (RB); sets CA from the carry out.
        PpuInstruction::Addc { rt, ra, rb, oe, rc } => {
            let a = state.gpr[ra as usize];
            let b = state.gpr[rb as usize];
            let (result, carry) = a.overflowing_add(b);
            state.set_xer_ca(carry);
            let ov = oe.then_some(((a ^ result) & (b ^ result)) as i64 >> 63 != 0);
            retire(state, rt, result, ov, rc)
        }
        // [PPC-Book1 p:54 s:3.3.8] subfe: ~(RA) + (RB) + CA; carry-in from XER[CA].
        PpuInstruction::Subfe { rt, ra, rb, oe, rc } => {
            let a = state.gpr[ra as usize];
            let b = state.gpr[rb as usize];
            let ca_in: u64 = state.xer_ca() as u64;
            let (s1, c1) = b.overflowing_add(!a);
            let (s2, c2) = s1.overflowing_add(ca_in);
            state.set_xer_ca(c1 || c2);
            let ov = oe.then_some(((b ^ a) & (b ^ s2)) as i64 >> 63 != 0);
            retire(state, rt, s2, ov, rc)
        }
        // [PPC-Book1 p:55 s:3.3.8] neg: RT <- ~(RA) + 1; OV set if RA is the most-negative value.
        PpuInstruction::Neg { rt, ra, oe, rc } => {
            let a = state.gpr[ra as usize];
            let result = (a as i64).wrapping_neg() as u64;
            let ov = oe.then_some(a == 0x8000_0000_0000_0000);
            retire(state, rt, result, ov, rc)
        }
        // [PPC-Book1 p:56 s:3.3.8] mullw: signed 32x32 product, low 32 bits sign-extended into RT.
        PpuInstruction::Mullw { rt, ra, rb, oe, rc } => {
            let a = state.gpr[ra as usize] as i32 as i64;
            let b = state.gpr[rb as usize] as i32 as i64;
            let product = a.wrapping_mul(b);
            let result = product as u64;
            let ov = oe.then_some(product < i32::MIN as i64 || product > i32::MAX as i64);
            retire(state, rt, result, ov, rc)
        }
        // [PPC-Book1 p:57 s:3.3.8] mulhwu: high word of the unsigned 32x32 product into RT[32:63]; RT[0:31], and CR0 LT, GT and EQ in 64-bit mode, are undefined.
        // CellGov writes RT[0:31] zero and CR0 compares that value, so a high-bit result is positive.
        // The reference console does the same, for a high-bit result too (probes
        // ppu_reference_vectors and ppu_mulhwu_high_bit).
        PpuInstruction::Mulhwu { rt, ra, rb, rc } => {
            let a = state.gpr[ra as usize] as u32 as u64;
            let b = state.gpr[rb as usize] as u32 as u64;
            let result = (a * b) >> 32;
            retire(state, rt, result, None, rc)
        }
        // [PPC-Book1 p:57 s:3.3.8] mulhw: high word of the signed 32x32 product into RT[32:63]; RT[0:31], and CR0 LT, GT and EQ in 64-bit mode, are undefined.
        // CellGov sign-extends the high word into RT[0:31] and CR0 compares that value; the reference
        // console does the same for a negative high word (probe ppu_reference_vectors, mulhw rows).
        PpuInstruction::Mulhw { rt, ra, rb, rc } => {
            let a = state.gpr[ra as usize] as i32 as i64;
            let b = state.gpr[rb as usize] as i32 as i64;
            let result = ((a * b) >> 32) as i32 as i64 as u64;
            retire(state, rt, result, None, rc)
        }
        // [PPC-Book1 p:57 s:3.3.8] mulhdu: high 64 bits of unsigned 64x64 product.
        PpuInstruction::Mulhdu { rt, ra, rb, rc } => {
            let a = state.gpr[ra as usize] as u128;
            let b = state.gpr[rb as usize] as u128;
            let result = ((a * b) >> 64) as u64;
            retire(state, rt, result, None, rc)
        }
        // [PPC-Book1 p:57 s:3.3.8] mulhd: high 64 bits of signed 64x64 product.
        PpuInstruction::Mulhd { rt, ra, rb, rc } => {
            let a = state.gpr[ra as usize] as i64 as i128;
            let b = state.gpr[rb as usize] as i64 as i128;
            let result = ((a * b) >> 64) as u64;
            retire(state, rt, result, None, rc)
        }
        // [PPC-Book1 p:54 s:3.3.8] adde: (RA) + (RB) + CA; carry-in from XER[CA], CA written.
        PpuInstruction::Adde { rt, ra, rb, oe, rc } => {
            let a = state.gpr[ra as usize];
            let b = state.gpr[rb as usize];
            let ca_in: u64 = state.xer_ca() as u64;
            let (sum1, c1) = a.overflowing_add(b);
            let (sum2, c2) = sum1.overflowing_add(ca_in);
            state.set_xer_ca(c1 || c2);
            let ov = oe.then_some(((a ^ sum2) & (b ^ sum2)) as i64 >> 63 != 0);
            retire(state, rt, sum2, ov, rc)
        }
        // [PPC-Book1 p:55 s:3.3.8] addze: (RA) + CA + 0; CA propagated from XER and updated.
        PpuInstruction::Addze { rt, ra, oe, rc } => {
            let a = state.gpr[ra as usize];
            let ca_in: u64 = state.xer_ca() as u64;
            let (sum, c) = a.overflowing_add(ca_in);
            state.set_xer_ca(c);
            let ov = oe.then_some(((a ^ sum) & (ca_in ^ sum)) as i64 >> 63 != 0);
            retire(state, rt, sum, ov, rc)
        }
        // [PPC-Book1 p:55 s:3.3.8] subfze: ~(RA) + CA + 0; symmetric to addze with RA inverted.
        PpuInstruction::Subfze { rt, ra, oe, rc } => {
            let a = !state.gpr[ra as usize];
            let ca_in: u64 = state.xer_ca() as u64;
            let (sum, c) = a.overflowing_add(ca_in);
            state.set_xer_ca(c);
            let ov = oe.then_some(((a ^ sum) & (ca_in ^ sum)) as i64 >> 63 != 0);
            retire(state, rt, sum, ov, rc)
        }
        // [PPC-Book1 p:55 s:3.3.8] subfme: ~(RA) + CA + (-1); -1 is u64::MAX in two's complement.
        PpuInstruction::Subfme { rt, ra, oe, rc } => {
            let a = !state.gpr[ra as usize];
            let ca_in: u64 = state.xer_ca() as u64;
            let (sum1, c1) = a.overflowing_add(u64::MAX);
            let (sum2, c2) = sum1.overflowing_add(ca_in);
            state.set_xer_ca(c1 || c2);
            // OV uses the i64 add overflow rule across the
            // two-step `a + (-1) + ca_in`; the equivalent
            // single-step is `a + (ca_in - 1)`.
            let ov = oe.then_some(((a ^ sum2) & (u64::MAX ^ sum2)) as i64 >> 63 != 0);
            retire(state, rt, sum2, ov, rc)
        }
        // [PPC-Book1 p:55 s:3.3.8] addme: (RA) + CA + (-1).
        PpuInstruction::Addme { rt, ra, oe, rc } => {
            let a = state.gpr[ra as usize];
            let ca_in: u64 = state.xer_ca() as u64;
            let (sum1, c1) = a.overflowing_add(u64::MAX);
            let (sum2, c2) = sum1.overflowing_add(ca_in);
            state.set_xer_ca(c1 || c2);
            let ov = oe.then_some(((a ^ sum2) & (u64::MAX ^ sum2)) as i64 >> 63 != 0);
            retire(state, rt, sum2, ov, rc)
        }
        // [PPC-Book1 p:58 s:3.3.8] divw: signed 32-bit divide; RT[0:31], and CR0 LT, GT and EQ in 64-bit mode, are undefined, and so is all of RT on overflow.
        // CellGov writes RT[0:31] zero, and 0 on overflow, and CR0 compares that zero-extended value,
        // as the reference console does (probes ppu_reference_vectors and ppu_divw_quotient).
        PpuInstruction::Divw { rt, ra, rb, oe, rc } => {
            let a = state.gpr[ra as usize] as i32;
            let b = state.gpr[rb as usize] as i32;
            let overflow = b == 0 || (a == i32::MIN && b == -1);
            let result = if overflow { 0 } else { a.wrapping_div(b) };
            let ov = oe.then_some(overflow);
            retire(state, rt, u64::from(result as u32), ov, rc)
        }
        // [PPC-Book1 p:59 s:3.3.8] divwu: unsigned 32-bit divide; RT[0:31], and CR0 LT, GT and EQ in 64-bit mode, are undefined, and so is all of RT on a zero divisor (OV set when OE=1).
        // CellGov writes RT[0:31] zero, and 0 for a zero divisor, and CR0 compares that value, so a
        // high-bit quotient is positive; the reference console does the same (probes ppu_int_edges
        // and ppu_reference_vectors).
        PpuInstruction::Divwu { rt, ra, rb, oe, rc } => {
            let a = state.gpr[ra as usize] as u32;
            let b = state.gpr[rb as usize] as u32;
            let overflow = b == 0;
            let result = if overflow { 0 } else { a / b };
            let ov = oe.then_some(overflow);
            retire(state, rt, result as u64, ov, rc)
        }
        // [PPC-Book1 p:58 s:3.3.8] divd: signed 64-bit divide; on a zero divisor or i64::MIN / -1, RT and (Rc=1) CR0 LT, GT and EQ are undefined (OV set when OE=1).
        // CellGov writes 0 there and CR0 compares it (EQ), as the reference console does
        // (probe ppu_reference_vectors).
        PpuInstruction::Divd { rt, ra, rb, oe, rc } => {
            let a = state.gpr[ra as usize] as i64;
            let b = state.gpr[rb as usize] as i64;
            let overflow = b == 0 || (a == i64::MIN && b == -1);
            let result = if overflow { 0 } else { a.wrapping_div(b) };
            let ov = oe.then_some(overflow);
            retire(state, rt, result as u64, ov, rc)
        }
        // [PPC-Book1 p:59 s:3.3.8] divdu: unsigned 64-bit divide; on a zero divisor, RT and (Rc=1) CR0 LT, GT and EQ are undefined (OV set when OE=1).
        // CellGov writes 0 there and CR0 compares it (EQ), as the reference console does
        // (probe ppu_reference_vectors).
        PpuInstruction::Divdu { rt, ra, rb, oe, rc } => {
            let a = state.gpr[ra as usize];
            let b = state.gpr[rb as usize];
            let overflow = b == 0;
            let result = if overflow { 0 } else { a / b };
            let ov = oe.then_some(overflow);
            retire(state, rt, result, ov, rc)
        }
        // [PPC-Book1 p:56 s:3.3.8] mulld: signed 64x64 product, low 64 bits placed into RT.
        PpuInstruction::Mulld { rt, ra, rb, oe, rc } => {
            let a = state.gpr[ra as usize] as i64;
            let b = state.gpr[rb as usize] as i64;
            let result = a.wrapping_mul(b) as u64;
            let ov = oe.then_some(a.checked_mul(b).is_none());
            retire(state, rt, result, ov, rc)
        }

        // Logical
        // [PPC-Book1 p:67 s:3.3.11] or: RA <- (RS) | (RB); X-form bit-parallel OR.
        PpuInstruction::Or { ra, rs, rb, rc } => {
            let result = state.gpr[rs as usize] | state.gpr[rb as usize];
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:68 s:3.3.11] orc: RA <- (RS) | ~(RB); OR with complement.
        PpuInstruction::Orc { ra, rs, rb, rc } => {
            let result = state.gpr[rs as usize] | !state.gpr[rb as usize];
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:67 s:3.3.11] and: RA <- (RS) & (RB); X-form bit-parallel AND.
        PpuInstruction::And { ra, rs, rb, rc } => {
            let result = state.gpr[rs as usize] & state.gpr[rb as usize];
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:68 s:3.3.11] nor: RA <- ~((RS) | (RB)); NOR.
        PpuInstruction::Nor { ra, rs, rb, rc } => {
            let result = !(state.gpr[rs as usize] | state.gpr[rb as usize]);
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:68 s:3.3.11] andc: RA <- (RS) & ~(RB); AND with complement.
        PpuInstruction::Andc { ra, rs, rb, rc } => {
            let result = state.gpr[rs as usize] & !state.gpr[rb as usize];
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:67 s:3.3.11] xor: RA <- (RS) XOR (RB); X-form bit-parallel XOR.
        PpuInstruction::Xor { ra, rs, rb, rc } => {
            let result = state.gpr[rs as usize] ^ state.gpr[rb as usize];
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:65 s:3.3.11] eqv: RA <- ~((RS) XOR (RB)); bit-parallel XNOR.
        PpuInstruction::Eqv { ra, rs, rb, rc } => {
            let result = !(state.gpr[rs as usize] ^ state.gpr[rb as usize]);
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:65 s:3.3.11] nand: RA <- ~((RS) & (RB)); bit-parallel NAND.
        PpuInstruction::Nand { ra, rs, rb, rc } => {
            let result = !(state.gpr[rs as usize] & state.gpr[rb as usize]);
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:65 s:3.3.11] andi.: RA <- (RS) & (zero-ext UI); always updates CR0.
        PpuInstruction::AndiDot { ra, rs, imm } => {
            let result = state.gpr[rs as usize] & imm as u64;
            retire(state, ra, result, None, true)
        }
        // [PPC-Book1 p:65 s:3.3.11] andis.: RA <- (RS) & (UI << 16); always updates CR0.
        PpuInstruction::AndisDot { ra, rs, imm } => {
            // andis. masks RS with (UI << 16); UI is zero-extended,
            // so high bits of the result above bit 31 stay clear.
            let result = state.gpr[rs as usize] & ((imm as u64) << 16);
            retire(state, ra, result, None, true)
        }

        // Shifts
        // [PPC-Book1 p:77 s:3.3.12.2] slw: shift left word; RB[58] selects 32+ shift -> zero result.
        PpuInstruction::Slw { ra, rs, rb, rc } => {
            let shift = state.gpr[rb as usize] & 0x3F;
            let val = state.gpr[rs as usize] as u32;
            let result = if shift < 32 { val << shift } else { 0 } as u64;
            // slw clears RA[0:31], so the 64-bit value CR0
            // compares is never negative: a word result with bit
            // 31 set reads GT. Srw has the same shape. The rlw*
            // mask is 64 bits wide and reaches the high half (see
            // the Rlwinm arm).
            // [PPC-Book1 p:77 s:3.3.12.2] slw places the word result in RA[32:63] and sets RA[0:31] to zero.
            // [PPC-Book1 p:71 s:3.3.12] Rotate/Shift Rc=1: first three CR0 bits set per 3.3.7 result test.
            // [PowerISA-3.1 p:I34 s:2.3.1] the result CR0 compares is the entire 64-bit value placed in the target register.
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:78 s:3.3.12.2] srw: shift right word logical; shift count from RB[58:63].
        PpuInstruction::Srw { ra, rs, rb, rc } => {
            let shift = state.gpr[rb as usize] & 0x3F;
            let val = state.gpr[rs as usize] as u32;
            let result = if shift < 32 { val >> shift } else { 0 } as u64;
            // srw clears RA[0:31], so CR0 never reads LT.
            // [PPC-Book1 p:78 s:3.3.12.2] srw places the word result in RA[32:63] and sets RA[0:31] to zero.
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:79 s:3.3.12.2] srawi: arithmetic right shift word immediate; CA from shifted-out 1s.
        PpuInstruction::Srawi { ra, rs, sh, rc } => {
            let val = state.gpr[rs as usize] as i32;
            let result = val >> sh;
            let ca = val < 0 && sh > 0 && (val as u32) << (32 - sh) != 0;
            let result_u = result as i64 as u64;
            state.set_xer_ca(ca);
            retire(state, ra, result_u, None, rc)
        }
        // [PPC-Book1 p:79 s:3.3.12.2] sraw: arithmetic right shift word; sign replicated, CA from lost 1s.
        PpuInstruction::Sraw { ra, rs, rb, rc } => {
            let shift = state.gpr[rb as usize] & 0x3F;
            let val = state.gpr[rs as usize] as i32;
            let (result, ca) = if shift < 32 {
                let r = val >> shift;
                let ca = val < 0 && shift > 0 && (val as u32) << (32 - shift as u32) != 0;
                (r, ca)
            } else {
                (val >> 31, val < 0)
            };
            let result_u = result as i64 as u64;
            state.set_xer_ca(ca);
            retire(state, ra, result_u, None, rc)
        }
        // [PPC-Book1 p:80 s:3.3.12.2] srad: arithmetic right shift doubleword; CA from lost 1-bits.
        PpuInstruction::Srad { ra, rs, rb, rc } => {
            let shift = state.gpr[rb as usize] & 0x7F;
            let val = state.gpr[rs as usize] as i64;
            let (result, ca) = if shift < 64 {
                let r = val >> shift;
                let ca = val < 0 && shift > 0 && (val as u64) << (64 - shift) != 0;
                (r, ca)
            } else {
                (val >> 63, val < 0)
            };
            state.set_xer_ca(ca);
            retire(state, ra, result as u64, None, rc)
        }
        // [PPC-Book1 p:79 s:3.3.12.2] sradi: arithmetic right shift doubleword immediate.
        PpuInstruction::Sradi { ra, rs, sh, rc } => {
            let shift = sh as u64;
            let val = state.gpr[rs as usize] as i64;
            let result = val >> shift;
            let ca = val < 0 && shift > 0 && (val as u64) << (64 - shift) != 0;
            state.set_xer_ca(ca);
            retire(state, ra, result as u64, None, rc)
        }
        // [PPC-Book1 p:77 s:3.3.12.2] sld: shift left doubleword; RB[57] selects 64+ -> zero.
        PpuInstruction::Sld { ra, rs, rb, rc } => {
            let shift = state.gpr[rb as usize] & 0x7F;
            let result = if shift < 64 {
                state.gpr[rs as usize] << shift
            } else {
                0
            };
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:78 s:3.3.12.2] srd: shift right doubleword logical; RB[57] selects 64+ -> zero.
        PpuInstruction::Srd { ra, rs, rb, rc } => {
            let shift = state.gpr[rb as usize] & 0x7F;
            let result = if shift < 64 {
                state.gpr[rs as usize] >> shift
            } else {
                0
            };
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:70 s:3.3.11] cntlzw: count leading zeros of low 32 bits of RS, range 0..=32.
        PpuInstruction::Cntlzw { ra, rs, rc } => {
            let val = state.gpr[rs as usize] as u32;
            let result = val.leading_zeros() as u64;
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:70 s:3.3.11] cntlzd: count leading zeros of 64-bit RS, range 0..=64.
        PpuInstruction::Cntlzd { ra, rs, rc } => {
            let result = state.gpr[rs as usize].leading_zeros() as u64;
            retire(state, ra, result, None, rc)
        }
        // [CBE-Handbook p:738 s:A.2.4.1] The PPE does not implement popcntb.
        PpuInstruction::Popcntb { ra: _, rs: _ } => {
            ExecuteVerdict::Fault(PpuFault::illegal("popcntb"))
        }
        // [PPC-Book1 p:64 s:3.3.10] tw: signed/unsigned 32-bit compare RA[32:63] vs RB[32:63], trap if any TO-selected condition holds.
        PpuInstruction::Tw { to, ra, rb } => {
            let a = state.gpr[ra as usize] as u32 as i32;
            let b = state.gpr[rb as usize] as u32 as i32;
            if trap_condition_matches(to, a as i64, b as i64, a as u32 as u64, b as u32 as u64) {
                ExecuteVerdict::Fault(PpuFault::trap(to))
            } else {
                ExecuteVerdict::Continue
            }
        }
        // [PPC-Book1 p:64 s:3.3.10] td: 64-bit signed/unsigned compare RA vs RB, trap if any TO-selected condition holds.
        PpuInstruction::Td { to, ra, rb } => {
            let a = state.gpr[ra as usize] as i64;
            let b = state.gpr[rb as usize] as i64;
            if trap_condition_matches(to, a, b, a as u64, b as u64) {
                ExecuteVerdict::Fault(PpuFault::trap(to))
            } else {
                ExecuteVerdict::Continue
            }
        }
        // [PPC-Book1 p:63 s:3.3.10] twi: EXTS((RA)32:63) against EXTS(SI), signed and unsigned.
        PpuInstruction::Twi { to, ra, imm } => {
            let a = state.gpr[ra as usize] as u32 as i32 as i64;
            let b = i64::from(imm);
            if trap_condition_matches(to, a, b, a as u64, b as u64) {
                ExecuteVerdict::Fault(PpuFault::trap(to))
            } else {
                ExecuteVerdict::Continue
            }
        }
        // [PPC-Book1 p:63 s:3.3.10] tdi: (RA) against EXTS(SI), signed and unsigned.
        PpuInstruction::Tdi { to, ra, imm } => {
            let a = state.gpr[ra as usize] as i64;
            let b = i64::from(imm);
            if trap_condition_matches(to, a, b, a as u64, b as u64) {
                ExecuteVerdict::Fault(PpuFault::trap(to))
            } else {
                ExecuteVerdict::Continue
            }
        }
        // [CBE-Handbook p:739 s:A.2.4.1] The PPE does not implement mcrxr.
        PpuInstruction::Mcrxr { bf: _ } => ExecuteVerdict::Fault(PpuFault::illegal("mcrxr")),
        PpuInstruction::PpeIllegal { raw } => {
            if let Some(verdict) = crate::supervisor::reserved_spr_move(raw, state) {
                return verdict;
            }
            match crate::instruction::ppe_illegal_mnemonic(raw) {
                Some(mnemonic) => ExecuteVerdict::Fault(PpuFault::illegal(mnemonic)),
                None => ExecuteVerdict::Fault(PpuFault::illegal("ppe-illegal word")),
            }
        }
        PpuInstruction::PpePrivileged { raw } => {
            if let Some(verdict) = crate::supervisor::execute(raw, state) {
                return verdict;
            }
            match crate::instruction::ppe_privileged_mnemonic(raw) {
                Some(mnemonic) => ExecuteVerdict::Fault(PpuFault::privileged(mnemonic)),
                None => ExecuteVerdict::Fault(PpuFault::privileged("ppe-privileged word")),
            }
        }
        // [PPC-Book1 p:69 s:3.3.11] extsh: sign-extend halfword RS[48:63] into RA.
        PpuInstruction::Extsh { ra, rs, rc } => {
            let result = state.gpr[rs as usize] as i16 as i64 as u64;
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:69 s:3.3.11] extsb: sign-extend byte RS[56:63] into RA.
        PpuInstruction::Extsb { ra, rs, rc } => {
            let result = state.gpr[rs as usize] as i8 as i64 as u64;
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:69 s:3.3.11] extsw: sign-extend word RS[32:63] into RA.
        PpuInstruction::Extsw { ra, rs, rc } => {
            let result = state.gpr[rs as usize] as i32 as i64 as u64;
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:66 s:3.3.11] ori: RA <- (RS) | zero-ext UI; ori 0,0,0 is the preferred no-op.
        PpuInstruction::Ori { ra, rs, imm } => {
            state.set_gpr(ra as usize, state.gpr[rs as usize] | imm as u64);
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:66 s:3.3.11] oris: RA <- (RS) | (UI << 16).
        PpuInstruction::Oris { ra, rs, imm } => {
            state.set_gpr(ra as usize, state.gpr[rs as usize] | ((imm as u64) << 16));
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:66 s:3.3.11] xori: RA <- (RS) XOR zero-ext UI.
        PpuInstruction::Xori { ra, rs, imm } => {
            state.set_gpr(ra as usize, state.gpr[rs as usize] ^ imm as u64);
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:66 s:3.3.11] xoris: RA <- (RS) XOR (UI << 16).
        PpuInstruction::Xoris { ra, rs, imm } => {
            state.set_gpr(ra as usize, state.gpr[rs as usize] ^ ((imm as u64) << 16));
            ExecuteVerdict::Continue
        }

        // Compare CR-field write: CR[4*BF .. 4*BF+3] <- c || XER_SO,
        // i.e. the SO bit is concatenated as the LSB of every compare
        // result. Without it, code that branches on SO after a
        // compare sees stale data.
        // [PPC-Book1 p:60 s:3.3.9] cmpi/cmpwi (L=0): signed compare 32-bit RA vs SI into CR field BF.
        PpuInstruction::Cmpwi { bf, ra, imm } => {
            let a = state.gpr[ra as usize] as i32;
            let b = imm as i32;
            state.set_cr_field(bf, cmp_cr_field(a < b, a > b, state.xer_so()));
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:61 s:3.3.9] cmpli/cmplwi (L=0): unsigned compare 32-bit RA vs zero-ext UI.
        PpuInstruction::Cmplwi { bf, ra, imm } => {
            let a = state.gpr[ra as usize] as u32;
            let b = imm as u32;
            state.set_cr_field(bf, cmp_cr_field(a < b, a > b, state.xer_so()));
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:60 s:3.3.9] cmpi/cmpdi (L=1): signed compare 64-bit RA vs SI.
        PpuInstruction::Cmpdi { bf, ra, imm } => {
            let a = state.gpr[ra as usize] as i64;
            let b = imm as i64;
            state.set_cr_field(bf, cmp_cr_field(a < b, a > b, state.xer_so()));
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:61 s:3.3.9] cmpli/cmpldi (L=1): unsigned compare 64-bit RA vs zero-ext UI.
        PpuInstruction::Cmpldi { bf, ra, imm } => {
            let a = state.gpr[ra as usize];
            let b = imm as u64;
            state.set_cr_field(bf, cmp_cr_field(a < b, a > b, state.xer_so()));
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:60 s:3.3.9] cmp/cmpw (L=0): signed compare of 32-bit RA vs RB.
        PpuInstruction::Cmpw { bf, ra, rb } => {
            let a = state.gpr[ra as usize] as i32;
            let b = state.gpr[rb as usize] as i32;
            state.set_cr_field(bf, cmp_cr_field(a < b, a > b, state.xer_so()));
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:61 s:3.3.9] cmpl/cmplw (L=0): unsigned compare of 32-bit RA vs RB.
        PpuInstruction::Cmplw { bf, ra, rb } => {
            let a = state.gpr[ra as usize] as u32;
            let b = state.gpr[rb as usize] as u32;
            state.set_cr_field(bf, cmp_cr_field(a < b, a > b, state.xer_so()));
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:60 s:3.3.9] cmp/cmpd (L=1): signed compare of 64-bit RA vs RB.
        PpuInstruction::Cmpd { bf, ra, rb } => {
            let a = state.gpr[ra as usize] as i64;
            let b = state.gpr[rb as usize] as i64;
            state.set_cr_field(bf, cmp_cr_field(a < b, a > b, state.xer_so()));
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:61 s:3.3.9] cmpl/cmpld (L=1): unsigned compare of 64-bit RA vs RB.
        PpuInstruction::Cmpld { bf, ra, rb } => {
            let a = state.gpr[ra as usize];
            let b = state.gpr[rb as usize];
            state.set_cr_field(bf, cmp_cr_field(a < b, a > b, state.xer_so()));
            ExecuteVerdict::Continue
        }

        // CR / SPR moves
        // [PPC-Book2 p:30 s:4.1] mftb: read 64-bit Time Base register into RT (TBR=268).
        // [PPC-Book2 p:30 s:4.2] Reading the time base has no effect on its value.
        PpuInstruction::Mftb { rt } => {
            state.clock_read = true;
            state.set_gpr(rt as usize, state.tb);
            ExecuteVerdict::Continue
        }
        // [PPC-Book2 p:30 s:4.1] mftbu: read TBU (high 32 bits of Time Base) into RT[32:63] (TBR=269).
        PpuInstruction::Mftbu { rt } => {
            state.clock_read = true;
            state.set_gpr(rt as usize, (state.tb >> 32) & 0xFFFF_FFFF);
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:83 s:3.3.13] mfcr: RT[32:63] <- CR; high 32 bits of RT cleared.
        PpuInstruction::Mfcr { rt } => {
            state.set_gpr(rt as usize, state.cr() as u64);
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:83 s:3.3.13] mtcrf: write CR fields selected by FXM mask from RS[32:63].
        PpuInstruction::Mtcrf { rs, crm } => {
            // Bits 32:63 of RS (the low 32 bits in little-endian
            // Rust terms) are placed into selected CR fields. Each
            // bit in CRM selects a 4-bit CR field.
            let val = state.gpr[rs as usize] as u32;
            for i in 0..8u8 {
                if crm & (1 << (7 - i)) != 0 {
                    let shift = (7 - i) * 4;
                    let field_bits = (val >> shift) & 0xF;
                    let mask = 0xF << shift;
                    state.set_cr((state.cr() & !mask) | (field_bits << shift));
                }
            }
            ExecuteVerdict::Continue
        }
        // [CBE-Handbook p:738 s:A.2.3.1] The PPE implements mfocrf as an optional Book I instruction.
        // [PowerISA-3.1 p:I128 s:3.3 Fixed-Point Facility Instructions] mfocrf with a one-hot FXM copies that CR field; the rest of RT is 0 from version 2.08 on and may not be 0 on an earlier processor; any other FXM leaves RT undefined.
        // The reference console fills RT[32:63] with the whole CR and RT[0:31] with 0 for
        // every FXM it ran, one-hot, zero or multi-bit, as mfcr does (probes
        // ppu_reference_vectors and ppu_ocrf_fxm).
        PpuInstruction::Mfocrf { rt, crm: _ } => {
            state.set_gpr(rt as usize, u64::from(state.cr()));
            ExecuteVerdict::Continue
        }
        // [CBE-Handbook p:738 s:A.2.3.1] The PPE implements mtocrf as an optional Book I instruction.
        // [PPC-Book1 p:124 s:5.1.1] mtocrf with a one-hot FXM writes that CR field; any other FXM leaves the whole CR undefined.
        // The reference console writes only the field of the leftmost FXM bit for every
        // multi-bit FXM it ran, with or without field 0, and leaves the CR unchanged for
        // FXM 0 (probes ppu_reference_vectors and ppu_ocrf_fxm).
        PpuInstruction::Mtocrf { rs, crm } => {
            if crm == 0 {
                return ExecuteVerdict::Continue;
            }
            let n = crm.leading_zeros() as u8;
            let val = state.gpr[rs as usize] as u32;
            let shift = (7 - n) * 4;
            let field_bits = ((val >> shift) & 0xF) as u8;
            state.set_cr_field(n, field_bits);
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:82 s:3.3.13] mflr: extended mnemonic for mfspr RT,LR (SPR 8).
        PpuInstruction::Mflr { rt } => {
            state.set_gpr(rt as usize, state.lr());
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:82 s:3.3.13] mtlr: extended mnemonic for mtspr LR,RS (SPR 8).
        PpuInstruction::Mtlr { rs } => {
            state.set_lr(state.gpr[rs as usize]);
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:82 s:3.3.13] mfctr: extended mnemonic for mfspr RT,CTR (SPR 9).
        PpuInstruction::Mfctr { rt } => {
            state.set_gpr(rt as usize, state.ctr());
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:82 s:3.3.13] mtctr: extended mnemonic for mtspr CTR,RS (SPR 9).
        PpuInstruction::Mtctr { rs } => {
            state.set_ctr(state.gpr[rs as usize]);
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:82 s:3.3.13] mfxer: extended mnemonic for mfspr RT,XER (SPR 1).
        PpuInstruction::Mfxer { rt } => {
            state.set_gpr(rt as usize, state.xer());
            ExecuteVerdict::Continue
        }
        // [PPC-Book1 p:81 s:3.3.13] mtxer: extended mnemonic for mtspr XER,RS (SPR 1); writes the architecturally-defined fields of XER.
        // The reserved bits read back 0, as on the reference console.
        PpuInstruction::Mtxer { rs } => {
            state.set_xer(state.gpr[rs as usize] & XER_IMPLEMENTED_BITS);
            ExecuteVerdict::Continue
        }
        // [AltiVec-PEM p:2-6 s:2.3.3 VRSAVE Register] mfvrsave:
        // extended mnemonic for mfspr RT, VRSAVE (SPR 256). Reads
        // the 32-bit VR-usage mask into rT; the upper 32 bits of
        // rT are zero (standard widening for a 32-bit SPR read).
        // A read before any write is legal and returns the reset value.
        PpuInstruction::Mfvrsave { rt } => {
            state.mfvrsave_executed = state.mfvrsave_executed.wrapping_add(1);
            state.set_gpr(rt as usize, u64::from(state.vrsave()));
            ExecuteVerdict::Continue
        }
        // CTRL names the reading hardware thread; the unit sets it from the
        // PPE placement for each batch.
        PpuInstruction::Mfctrl { rt } => {
            state.set_gpr(rt as usize, u64::from(state.ctrl));
            ExecuteVerdict::Continue
        }
        // A title process reads SPRG3 as the reference console reads it
        // from a process's main thread.
        // [PPC-Book3 p:16 s:3.3.3] Problem-state software may copy SPRG3 to a GPR, so a thread with supervisor registers reads the SPRG3 the kernel wrote.
        PpuInstruction::Mfsprg3 { rt } => {
            let sprg3 = state.supervisor().map_or(PS3_PROCESS_SPRG3, |s| s.sprg[3]);
            state.set_gpr(rt as usize, sprg3);
            ExecuteVerdict::Continue
        }
        // [AltiVec-PEM p:2-6 s:2.3.3 VRSAVE Register] mtvrsave:
        // extended mnemonic for mtspr VRSAVE, RS (SPR 256). Writes
        // the low 32 bits of rS into VRSAVE; the upper 32 bits of
        // rS are architecturally ignored (VRSAVE is 32-bit).
        PpuInstruction::Mtvrsave { rs } => {
            state.set_vrsave(state.gpr[rs as usize] as u32);
            state.vrsave_written = true;
            ExecuteVerdict::Continue
        }

        // Rotate / mask
        // [PPC-Book1 p:73 s:3.3.12] rlwinm: rotate left 32 bits by SH, AND with mask MB..ME.
        PpuInstruction::Rlwinm {
            ra,
            rs,
            sh,
            mb,
            me,
            rc,
        } => {
            let val = state.gpr[rs as usize] as u32;
            let rotated = rotl32(val, sh as u32);
            let mask = mask64(mb + 32, me + 32);
            let result = rotated & mask;
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:76 s:3.3.12] rlwimi: rotate left word, insert under MASK(MB+32, ME+32) into RA.
        PpuInstruction::Rlwimi {
            ra,
            rs,
            sh,
            mb,
            me,
            rc,
        } => {
            let val = state.gpr[rs as usize] as u32;
            let rotated = rotl32(val, sh as u32);
            let mask = mask64(mb + 32, me + 32);
            let merged = (rotated & mask) | (state.gpr[ra as usize] & !mask);
            retire(state, ra, merged, None, rc)
        }
        // [PPC-Book1 p:75 s:3.3.12] rlwnm: rotate left word by RB[59:63], AND with mask MB..ME.
        PpuInstruction::Rlwnm {
            ra,
            rs,
            rb,
            mb,
            me,
            rc,
        } => {
            let val = state.gpr[rs as usize] as u32;
            let n = (state.gpr[rb as usize] & 0x1F) as u32;
            let rotated = rotl32(val, n);
            let mask = mask64(mb + 32, me + 32);
            let result = rotated & mask;
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:72 s:3.3.12] rldicl: rotate left doubleword immediate, mask MB..63 (clear left).
        PpuInstruction::Rldicl { ra, rs, sh, mb, rc } => {
            let rotated = state.gpr[rs as usize].rotate_left(sh as u32);
            let result = rotated & mask64(mb, 63);
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:72 s:3.3.12] rldicr: rotate left doubleword immediate, mask 0..ME (clear right).
        PpuInstruction::Rldicr { ra, rs, sh, me, rc } => {
            let rotated = state.gpr[rs as usize].rotate_left(sh as u32);
            let result = rotated & mask64(0, me);
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:73 s:3.3.12] rldic: rotate left doubleword imm, mask MB..63-SH (clear).
        PpuInstruction::Rldic { ra, rs, sh, mb, rc } => {
            let rotated = state.gpr[rs as usize].rotate_left(sh as u32);
            let me = 63u8.saturating_sub(sh);
            let result = rotated & mask64(mb, me);
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:76 s:3.3.12] rldimi: rotate left doubleword imm, insert under mask MB..63-SH.
        PpuInstruction::Rldimi { ra, rs, sh, mb, rc } => {
            let rotated = state.gpr[rs as usize].rotate_left(sh as u32);
            let me = 63u8.saturating_sub(sh);
            let mask = mask64(mb, me);
            let prior = state.gpr[ra as usize];
            let result = (rotated & mask) | (prior & !mask);
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:75 s:3.3.12] rldcl: ROTL64(RS, RB[58:63]) & MASK(mb, 63).
        PpuInstruction::Rldcl { ra, rs, rb, mb, rc } => {
            let sh = (state.gpr[rb as usize] & 0x3F) as u32;
            let rotated = state.gpr[rs as usize].rotate_left(sh);
            let result = rotated & mask64(mb, 63);
            retire(state, ra, result, None, rc)
        }
        // [PPC-Book1 p:75 s:3.3.12] rldcr: ROTL64(RS, RB[58:63]) & MASK(0, me).
        PpuInstruction::Rldcr { ra, rs, rb, me, rc } => {
            let sh = (state.gpr[rb as usize] & 0x3F) as u32;
            let rotated = state.gpr[rs as usize].rotate_left(sh);
            let result = rotated & mask64(0, me);
            retire(state, ra, result, None, rc)
        }

        _ => unreachable!("alu::execute called with non-ALU variant"),
    }
}

/// Write `result` to GPR `reg`, then run the shared OE and Rc tail.
///
/// Pass `ov` as `Some` only for OE=1; OE=0 leaves `XER[OV]` untouched.
/// OV lands before CR0 because CR0 copies its SO bit from XER.
///
/// [PPC-Book1 p:18 s:2.3.1] fixed-point Rc=1 sets `CR0[0:2]` from a signed compare of the result with zero and copies `XER[SO]` into `CR0[3]`.
/// [PPC-Book1 p:32 s:3.2.2] OE=1 writes `XER[OV]` and sets SO when OV is set; OE=0 leaves both alone.
#[inline]
fn retire(
    state: &mut PpuState,
    reg: u8,
    result: u64,
    ov: Option<bool>,
    rc: bool,
) -> ExecuteVerdict {
    state.set_gpr(reg as usize, result);
    if let Some(ov) = ov {
        state.set_xer_ov(ov);
    }
    if rc {
        state.set_cr0_from_result(result);
    }
    ExecuteVerdict::Continue
}

/// AND each TO bit against its corresponding `tw`/`td` comparison
/// outcome and return whether any condition fires.
///
/// TO bits per PPC numbering (MSB-first within the 5-bit field):
/// bit 0 = signed less, bit 1 = signed greater, bit 2 = equal,
/// bit 3 = unsigned less, bit 4 = unsigned greater. Our `to: u8`
/// holds the field with bit 4 (the MSB) = signed-less.
///
/// [PPC-Book1 p:62 s:3.3.10] TO-bit-to-condition mapping for tw / td.
fn trap_condition_matches(
    to: u8,
    a_signed: i64,
    b_signed: i64,
    a_unsigned: u64,
    b_unsigned: u64,
) -> bool {
    ((to >> 4) & 1 != 0 && a_signed < b_signed)
        || ((to >> 3) & 1 != 0 && a_signed > b_signed)
        || ((to >> 2) & 1 != 0 && a_signed == b_signed)
        || ((to >> 1) & 1 != 0 && a_unsigned < b_unsigned)
        || (to & 1 != 0 && a_unsigned > b_unsigned)
}

/// [PPC-Book1 p:71 s:3.3.12] ROTL32 duplicates the rotated word in both halves.
pub(super) fn rotl32(value: u32, shift: u32) -> u64 {
    let rotated = u64::from(value.rotate_left(shift));
    rotated | (rotated << 32)
}

/// 64-bit PPC mask from MSB-numbered bits `mb..=me`; `mb > me` wraps
/// to `[0..me]` and `[mb..63]`.
///
/// [PPC-Book1 p:71 s:3.3.12] MD/MDS-form 64-bit MASK function: `bits[mb:me]` = 1, wrapping.
pub(super) fn mask64(mb: u8, me: u8) -> u64 {
    let all = 0xFFFF_FFFF_FFFF_FFFFu64;
    if mb <= me {
        let top = all >> mb;
        let bottom = all << (63 - me);
        top & bottom
    } else {
        let top = all << (63 - me);
        let bottom = all >> mb;
        top | bottom
    }
}

#[cfg(test)]
#[path = "tests/alu_tests.rs"]
mod tests;
