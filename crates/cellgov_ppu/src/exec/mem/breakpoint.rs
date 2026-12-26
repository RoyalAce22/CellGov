//! The data address breakpoint match of a load or store.
//!
//! [PPC-Book3 p:40 s:4.7] A load or store matches when any byte that it accesses is in the breakpoint's doubleword.
//! [PPC-Book3 p:40 s:4.7] A cache management instruction other than `dcbz` never matches.

use super::execute::{invalid_form, lswx_is_invalid};
use super::scalar::{scalar, Dest, Scalar, Src};
use super::string::bytes_before_collision;
use crate::exec::memory_helpers::Width;
use crate::exec::{PpuFault, PpuInterrupt};
use crate::instruction::PpuInstruction;
use crate::state::{effective_address, PpuState};
use cellgov_ps3_abi::hw::ppu::DCBZ_BLOCK_BYTES;

/// How the PPE makes the access of a load or store.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Access {
    /// One access. A match alters no register and no byte of storage.
    ///
    /// [CBE-Handbook p:250 s:9.5.3.1] For a nonmicrocoded instruction, the PPE alters and accesses no byte of storage when a match occurs.
    Whole,
    /// A microcode sequence of accesses in address order. A match past
    /// the first access can follow accesses that the PPE performed.
    Sequence,
    /// A vector element load, which reads the quadword around the element.
    Element,
    /// An access for which Book III leaves the match undefined.
    ///
    /// [PPC-Book3 p:40 s:4.7] Whether a match occurs is undefined for a `dcbz` and for a load or store string of zero length.
    Undefined,
}

/// The storage operand of a load or store.
struct Operand {
    /// The effective address of the instruction.
    ea: u64,
    /// The first byte of the operand.
    start: u64,
    /// The number of bytes, which wrap from 2^64 - 1 to 0.
    len: u64,
    store: bool,
    access: Access,
}

impl Operand {
    /// Whether one of the `len` bytes at `start` is in the doubleword at
    /// `doubleword`.
    fn holds(start: u64, len: u64, doubleword: u64) -> bool {
        len != 0 && doubleword.wrapping_sub(start & !7) < (start & 7) + len
    }
}

/// The access of a scalar load or store of `width` at `ea`.
///
/// `algebraic` names a load algebraic, and `float` an FPR operand.
///
/// [CBE-Handbook p:729 s:A.1 Table A-4] A load algebraic always runs as microcode, by byte.
/// [CBE-Handbook p:730 s:A.1.3.2] A fixed-point load or store that crosses a 32-byte boundary runs as microcode, and so does a floating-point doubleword that is word-aligned but not doubleword-aligned.
fn scalar_access(ea: u64, width: Width, algebraic: bool, float: bool) -> Access {
    let len = u64::from(width.bytes());
    let microcoded = if float {
        ea & 3 == 0 && ea & (len - 1) != 0
    } else {
        algebraic || (ea & 31) + len > 32
    };
    if microcoded {
        Access::Sequence
    } else {
        Access::Whole
    }
}

/// The storage operand of `insn` on `state`, or `None` when it accesses
/// no storage that a breakpoint covers.
///
/// An invalid form gives the bytes that it loads ahead of its collision.
fn operand(insn: &PpuInstruction, state: &PpuState) -> Option<Operand> {
    use PpuInstruction as I;
    let at = |ea, len, store, access| Operand {
        ea,
        start: ea,
        len,
        store,
        access,
    };
    if let Some(form) = scalar(insn) {
        if form.invalid_update().is_some() {
            return None;
        }
        let (ea, width, store, algebraic, float) = match form {
            Scalar::Load(ea, width, dest, _) => (
                ea,
                width,
                false,
                matches!(dest, Dest::Sign(_)),
                matches!(dest, Dest::Fpr(_)),
            ),
            Scalar::Store(ea, width, src, _) => (
                ea,
                width,
                true,
                false,
                matches!(src, Src::Fpr(_) | Src::FprBits(_)),
            ),
        };
        let ea = ea.resolve(state);
        let access = scalar_access(ea, width, algebraic, float);
        return Some(at(ea, u64::from(width.bytes()), store, access));
    }
    let ahead = |valid: u64| invalid_form(insn).map_or(valid, |form| form.ahead);
    let string_len = |nb: u8| if nb == 0 { 32 } else { u64::from(nb) };
    // A zero-length string takes its EA as one byte, so that a breakpoint
    // there reaches the undefined case.
    let counted = |ea, n: u64, store| match n {
        0 => at(ea, 1, store, Access::Undefined),
        n => at(ea, n, store, Access::Sequence),
    };
    Some(match *insn {
        I::Lmw { rt, ra, imm } => at(
            state.ea_d_form(ra, imm),
            ahead(4 * (32 - u64::from(rt))),
            false,
            Access::Sequence,
        ),
        I::Stmw { rs, ra, imm } => at(
            state.ea_d_form(ra, imm),
            4 * (32 - u64::from(rs)),
            true,
            Access::Sequence,
        ),
        I::Lswi { ra, nb, .. } => at(
            effective_address(state.ra_or_zero(ra)),
            ahead(string_len(nb)),
            false,
            Access::Sequence,
        ),
        I::Stswi { ra, nb, .. } => at(
            effective_address(state.ra_or_zero(ra)),
            string_len(nb),
            true,
            Access::Sequence,
        ),
        I::Lswx { rt, ra, rb } => {
            let (ea, n) = (state.ea_x_form(ra, rb), usize::from(state.xer_tbc()));
            if lswx_is_invalid(rt, n, ra, rb) {
                let ahead = bytes_before_collision(rt, n, &[ra, rb]);
                at(ea, ahead, false, Access::Sequence)
            } else {
                counted(ea, n as u64, false)
            }
        }
        I::Stswx { ra, rb, .. } => {
            counted(state.ea_x_form(ra, rb), u64::from(state.xer_tbc()), true)
        }
        // [CBE-Handbook p:250 s:9.5.3.1] A match occurs for an stwcx. or stdcx. whatever the reservation.
        I::Lwarx { ra, rb, .. } => at(state.ea_x_form(ra, rb), 4, false, Access::Whole),
        I::Ldarx { ra, rb, .. } => at(state.ea_x_form(ra, rb), 8, false, Access::Whole),
        I::Stwcx { ra, rb, .. } => at(state.ea_x_form(ra, rb), 4, true, Access::Whole),
        I::Stdcx { ra, rb, .. } => at(state.ea_x_form(ra, rb), 8, true, Access::Whole),
        // [CBE-Handbook p:744 s:A.3.3 Table A-9] Note 4: lvlx and lvrx access data only up to a 16-byte boundary.
        I::Lvlx { ra, rb, .. } | I::Lvlxl { ra, rb, .. } => {
            let ea = state.ea_x_form(ra, rb);
            at(ea, 16 - (ea & 15), false, Access::Whole)
        }
        I::Stvlx { ra, rb, .. } | I::Stvlxl { ra, rb, .. } => {
            let ea = state.ea_x_form(ra, rb);
            at(ea, 16 - (ea & 15), true, Access::Whole)
        }
        I::Lvrx { ra, rb, .. } | I::Lvrxl { ra, rb, .. } => {
            let ea = state.ea_x_form(ra, rb);
            Operand {
                start: ea & !15,
                ..at(ea, ea & 15, false, Access::Whole)
            }
        }
        I::Stvrx { ra, rb, .. } | I::Stvrxl { ra, rb, .. } => {
            let ea = state.ea_x_form(ra, rb);
            Operand {
                start: ea & !15,
                ..at(ea, ea & 15, true, Access::Whole)
            }
        }
        I::Lvx { ra, rb, .. } | I::Lvxl { ra, rb, .. } => {
            at(state.ea_x_form(ra, rb) & !15, 16, false, Access::Whole)
        }
        I::Stvx { ra, rb, .. } | I::Stvxl { ra, rb, .. } => {
            at(state.ea_x_form(ra, rb) & !15, 16, true, Access::Whole)
        }
        I::Lvebx { ra, rb, .. } => at(state.ea_x_form(ra, rb), 1, false, Access::Element),
        I::Lvehx { ra, rb, .. } => at(state.ea_x_form(ra, rb) & !1, 2, false, Access::Element),
        I::Lvewx { ra, rb, .. } => at(state.ea_x_form(ra, rb) & !3, 4, false, Access::Element),
        I::Stvebx { ra, rb, .. } => at(state.ea_x_form(ra, rb), 1, true, Access::Whole),
        I::Stvehx { ra, rb, .. } => at(state.ea_x_form(ra, rb) & !1, 2, true, Access::Whole),
        I::Stvewx { ra, rb, .. } => at(state.ea_x_form(ra, rb) & !3, 4, true, Access::Whole),
        I::Dcbz { ra, rb } => {
            let (ea, len) = (state.ea_x_form(ra, rb), DCBZ_BLOCK_BYTES as u64);
            Operand {
                start: ea & !(len - 1),
                ..at(ea, len, true, Access::Undefined)
            }
        }
        _ => return None,
    })
}

/// The data storage interrupt that `insn` takes for a match of the armed
/// data address breakpoint of `state`, or `None` when it matches none.
///
/// The PPE takes this interrupt ahead of every other data storage,
/// data segment and alignment interrupt, so the caller asks before the
/// access.
///
/// The result is a CellGov stop where the documents do not give what the
/// PPE does:
/// - a match whose occurrence Book III leaves undefined;
/// - a match past the first doubleword of a microcode sequence, after
///   earlier accesses that the PPE possibly performed;
/// - a breakpoint on the bytes that a vector element load reads around
///   its element.
///
/// [CBE-Handbook p:290 s:9.10] Table 9-39: the data storage interrupt that the DABR causes comes ahead of the alignment, data segment and page fault interrupts.
/// [PPC-Book3 p:76 s:5.8] The illegal-instruction program interrupt of a load or store comes ahead of its data storage interrupt.
pub(crate) fn breakpoint_fault(insn: &PpuInstruction, state: &PpuState) -> Option<PpuFault> {
    let breakpoint = state.supervisor()?.breakpoint;
    let operand = operand(insn, state)?;
    if !breakpoint.watches(operand.store) {
        return None;
    }
    let doubleword = breakpoint.doubleword();
    let unmodelled = |what| Some(PpuFault::Unmodelled(what));
    if !Operand::holds(operand.start, operand.len, doubleword) {
        let around = operand.access == Access::Element && operand.start & !15 == doubleword & !15;
        return if around {
            unmodelled("a data address breakpoint beside the element of a vector element load")
        } else {
            None
        };
    }
    match operand.access {
        Access::Undefined => unmodelled(
            "a data address breakpoint on a dcbz or a zero-length string, where a match is undefined",
        ),
        Access::Sequence if operand.start & !7 != doubleword => unmodelled(
            "a data address breakpoint past the first doubleword of a microcoded load or store",
        ),
        Access::Whole | Access::Sequence | Access::Element => {
            Some(PpuFault::Interrupt(PpuInterrupt::DataBreakpoint {
                ea: operand.ea,
                store: operand.store,
            }))
        }
    }
}
