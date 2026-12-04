//! SPU instruction encoders for the hand-assembled test programs.
//!
//! The integration tests mount this file as `asm`. The unit tests mount
//! the same file as `crate::test_asm`. Each encoder takes its operands
//! in assembler order. A channel is a `u8` and a register is a `u32`,
//! so the compiler refuses a swapped call that passes typed values.

use cellgov_ps3_abi::hw::spu_isa::{row_named, SPU_OPCODE_MAP};

/// The canonical word of `mnemonic`: its opcode, with every operand field zero.
///
/// # Panics
///
/// Panics when no row of the opcode map has the name `mnemonic`.
pub(crate) fn opcode(mnemonic: &str) -> u32 {
    let row = row_named(mnemonic).unwrap_or_else(|| panic!("{mnemonic}"));
    SPU_OPCODE_MAP[row].canonical_word()
}

/// [SPU-ISA p:28 s:2.3] RR: RB in bits 11:17, RA in 18:24, RT in 25:31.
pub(crate) fn rr_named(mnemonic: &str, rt: u32, ra: u32, rb: u32) -> u32 {
    opcode(mnemonic) | rb << 14 | ra << 7 | rt
}

/// [SPU-ISA p:28 s:2.3] RRR: RT in bits 4:10, RB in 11:17, RA in 18:24, RC in 25:31.
pub(crate) fn rrr_named(mnemonic: &str, rt: u32, ra: u32, rb: u32, rc: u32) -> u32 {
    opcode(mnemonic) | rt << 21 | rb << 14 | ra << 7 | rc
}

/// [SPU-ISA p:28 s:2.3] RR and RI7: 11-bit opcode, RB or I7, RA, RT.
pub(crate) const fn rr(op: u32, rt: u32, ra: u32, rb: u32) -> u32 {
    op << 21 | rb << 14 | ra << 7 | rt
}

/// [SPU-ISA p:28 s:2.3] RRR: 4-bit opcode, RT, RB, RA, RC.
pub(crate) const fn rrr(op: u32, rt: u32, ra: u32, rb: u32, rc: u32) -> u32 {
    op << 28 | rt << 21 | rb << 14 | ra << 7 | rc
}

/// [SPU-ISA p:29 s:2.3] RI10: 8-bit opcode, I10, RA, RT.
pub(crate) const fn ri10(op: u32, rt: u32, ra: u32, i10: u32) -> u32 {
    op << 24 | (i10 & 0x3FF) << 14 | ra << 7 | rt
}

/// [SPU-ISA p:29 s:2.3] RI16: 9-bit opcode, I16, RT.
pub(crate) const fn ri16(op: u32, rt: u32, i16: u32) -> u32 {
    op << 23 | (i16 & 0xFFFF) << 7 | rt
}

/// `wrch $ch<ch>, rt` -- the channel sits in the RA field.
pub(crate) const fn wrch(ch: u8, rt: u32) -> u32 {
    rr(0x10D, rt, ch as u32, 0)
}

/// `rdch rt, $ch<ch>`.
pub(crate) const fn rdch(rt: u32, ch: u8) -> u32 {
    rr(0x00D, rt, ch as u32, 0)
}

/// `rchcnt rt, $ch<ch>`.
pub(crate) const fn rchcnt(rt: u32, ch: u8) -> u32 {
    rr(0x00F, rt, ch as u32, 0)
}

/// `il rt, imm` -- the low 16 bits of `imm` are the immediate.
pub(crate) const fn il(rt: u32, imm: u32) -> u32 {
    ri16(0x081, rt, imm)
}

/// `ila rt, imm` -- the low 18 bits of `imm` are the immediate.
pub(crate) const fn ila(rt: u32, imm: u32) -> u32 {
    0x21 << 25 | (imm & 0x3_FFFF) << 7 | rt
}

/// `ilhu rt, imm` -- the immediate lands in the upper halfword.
pub(crate) const fn ilhu(rt: u32, imm: u32) -> u32 {
    ri16(0x082, rt, imm)
}

/// `iohl rt, imm` -- OR the immediate into the lower halfword.
pub(crate) const fn iohl(rt: u32, imm: u32) -> u32 {
    ri16(0x0C1, rt, imm)
}

/// `a rt, ra, rb`.
pub(crate) const fn a(rt: u32, ra: u32, rb: u32) -> u32 {
    rr(0x0C0, rt, ra, rb)
}

/// `ai rt, ra, imm`.
pub(crate) const fn ai(rt: u32, ra: u32, imm: u32) -> u32 {
    ri10(0x1C, rt, ra, imm)
}

/// `lqd rt, 16*i10(ra)`.
pub(crate) const fn lqd(rt: u32, i10: u32, ra: u32) -> u32 {
    ri10(0x34, rt, ra, i10)
}

/// `stqd rt, 16*i10(ra)`.
pub(crate) const fn stqd(rt: u32, i10: u32, ra: u32) -> u32 {
    ri10(0x24, rt, ra, i10)
}

/// `lqa rt, addr` -- `addr` is a byte address.
pub(crate) const fn lqa(rt: u32, addr: u32) -> u32 {
    ri16(0x061, rt, addr >> 2)
}

/// `stqa rt, addr` -- `addr` is a byte address.
pub(crate) const fn stqa(rt: u32, addr: u32) -> u32 {
    ri16(0x041, rt, addr >> 2)
}

/// `stop code` -- the low 14 bits of `code` are the signal type.
pub(crate) const fn stop(code: u32) -> u32 {
    code & 0x3FFF
}

#[cfg(test)]
#[path = "asm_round_trip.rs"]
mod round_trip;
