//! The loads and the stores that the CTR flow places in the stack.

use super::constants::{GprStep, Step};
use super::slot_set::Slot;
use crate::instruction::PpuInstruction;

/// The offsets from r1 that a displacement can reach.
///
/// A move of r1 keeps no slot by its offset out of this range, so a loop
/// that moves r1 keeps a finite set of slots.
///
/// [PPC-Book1 p:37 s:3.3.2] `lwz` computes EA as (RA|0) + EXTS(D), with D a 16-bit field.
pub(super) const SLOT_REACH: std::ops::Range<i64> = -(1 << 15)..(1 << 15);

/// The constant that `decoded` adds to r1, for a word that moves r1 by a
/// constant.
///
/// [PPC-Book1 p:51 s:3.3.8] `addi` and `addis` add EXTS(SI) or EXTS(SI || 0x0000) to RA, or to 0 when RA is 0.
/// [PPC-Book1 p:40 s:3.3.3] A store with update places EA into RA.
pub(super) fn r1_move(decoded: &PpuInstruction, access: Option<&StackAccess>) -> Option<i64> {
    if let Some(by) = access.and_then(|access| access.moves_r1) {
        return Some(by);
    }
    match GprStep::of(*decoded)? {
        GprStep {
            rt: 1,
            source: Some(1),
            step: Step::Add(by),
        } => Some(by),
        _ => None,
    }
}

/// How a load fills the bytes of RT that it does not load, or
/// [`Load::None`] for a store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Load {
    /// A store, which loads no GPR.
    None,
    /// A load that sets the other bytes to 0.
    Zero,
    /// A load that copies the high-order bit of the loaded bytes into the
    /// other bytes.
    Sign,
}

impl Load {
    /// The 64-bit value of the low-order `width` bytes of `value`.
    pub(super) fn extend(self, value: u64, width: u8) -> u64 {
        let bits = 8 * u32::from(width);
        if bits >= 64 {
            return value;
        }
        let low = value & ((1 << bits) - 1);
        if self == Self::Sign && low >> (bits - 1) & 1 != 0 {
            low | (u64::MAX << bits)
        } else {
            low
        }
    }
}

/// The slot of one register that a word loads or stores at a constant
/// offset from r1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Part {
    pub(super) slot: Slot,
    /// The GPR, or `None` for the FPR of a floating-point load or store.
    pub(super) gpr: Option<u8>,
    /// The number of low-order bits of the GPR below the bytes that the
    /// word moves.
    ///
    /// The value is 0 for each word other than a string word. A string
    /// word moves the high-order bytes of the low-order word of its last
    /// GPR.
    pub(super) shift: u32,
}

/// A load or a store that a word makes at a constant offset from r1, or
/// from the base of its EA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StackAccess {
    pub(super) load: Load,
    /// The slot of each register that the word loads or stores.
    pub(super) parts: Vec<Part>,
    /// The constant that the update form adds to RA.
    pub(super) moves_r1: Option<i64>,
}

/// A load or a store with EA = (RA|0) + (RB).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Indexed {
    pub(super) ra: u8,
    pub(super) rb: u8,
    /// The access, with the slot of its register at 0 from EA.
    pub(super) access: StackAccess,
    /// Whether the word reverses the order of the bytes that it moves.
    pub(super) reversed: bool,
}

impl Indexed {
    /// The access of `decoded`, or `None` for a word that is not an
    /// indexed load or store of one register.
    ///
    /// [PPC-Book1 p:33 s:3.3.2] An indexed load computes EA as (RA|0) + (RB), and its update form also writes the EA into RA.
    /// [PPC-Book1 p:40 s:3.3.3] An indexed store computes EA as (RA|0) + (RB), and its update form also writes the EA into RA.
    /// [PPC-Book1 p:44 s:3.3.4] `lhbrx` and `lwbrx` load the bytes of the halfword or the word at EA in reverse order.
    /// [PPC-Book1 p:45 s:3.3.4] `sthbrx` and `stwbrx` store the bytes of RS in reverse order.
    /// [PPC-Book1 p:104 s:4.6.2] An indexed floating-point load computes EA as (RA|0) + (RB).
    /// [PPC-Book1 p:107 s:4.6.3] An indexed floating-point store computes EA as (RA|0) + (RB).
    pub(super) fn of(decoded: &PpuInstruction) -> Option<Self> {
        use PpuInstruction as I;
        let (load, ra, rb, width, gpr, reversed) = match *decoded {
            I::Lbzx { rt, ra, rb } | I::Lbzux { rt, ra, rb } => {
                (Load::Zero, ra, rb, 1, Some(rt), false)
            }
            I::Lhzx { rt, ra, rb } | I::Lhzux { rt, ra, rb } => {
                (Load::Zero, ra, rb, 2, Some(rt), false)
            }
            I::Lhax { rt, ra, rb } | I::Lhaux { rt, ra, rb } => {
                (Load::Sign, ra, rb, 2, Some(rt), false)
            }
            I::Lwzx { rt, ra, rb } | I::Lwzux { rt, ra, rb } | I::Lwarx { rt, ra, rb, .. } => {
                (Load::Zero, ra, rb, 4, Some(rt), false)
            }
            I::Lwax { rt, ra, rb } | I::Lwaux { rt, ra, rb } => {
                (Load::Sign, ra, rb, 4, Some(rt), false)
            }
            I::Ldx { rt, ra, rb } | I::Ldux { rt, ra, rb } | I::Ldarx { rt, ra, rb, .. } => {
                (Load::Zero, ra, rb, 8, Some(rt), false)
            }
            I::Lhbrx { rt, ra, rb } => (Load::Zero, ra, rb, 2, Some(rt), true),
            I::Lwbrx { rt, ra, rb } => (Load::Zero, ra, rb, 4, Some(rt), true),
            I::Ldbrx { rt, ra, rb } => (Load::Zero, ra, rb, 8, Some(rt), true),
            I::Stbx { rs, ra, rb } | I::Stbux { rs, ra, rb } => {
                (Load::None, ra, rb, 1, Some(rs), false)
            }
            I::Sthx { rs, ra, rb } | I::Sthux { rs, ra, rb } => {
                (Load::None, ra, rb, 2, Some(rs), false)
            }
            I::Stwx { rs, ra, rb } | I::Stwux { rs, ra, rb } | I::Stwcx { rs, ra, rb } => {
                (Load::None, ra, rb, 4, Some(rs), false)
            }
            I::Stdx { rs, ra, rb } | I::Stdux { rs, ra, rb } | I::Stdcx { rs, ra, rb } => {
                (Load::None, ra, rb, 8, Some(rs), false)
            }
            I::Sthbrx { rs, ra, rb } => (Load::None, ra, rb, 2, Some(rs), true),
            I::Stwbrx { rs, ra, rb } => (Load::None, ra, rb, 4, Some(rs), true),
            I::Sdbrx { rs, ra, rb } => (Load::None, ra, rb, 8, Some(rs), true),
            I::Lfsx { ra, rb, .. } | I::Lfsux { ra, rb, .. } => {
                (Load::Zero, ra, rb, 4, None, false)
            }
            I::Lfdx { ra, rb, .. } | I::Lfdux { ra, rb, .. } => {
                (Load::Zero, ra, rb, 8, None, false)
            }
            I::Stfsx { ra, rb, .. } | I::Stfsux { ra, rb, .. } | I::Stfiwx { ra, rb, .. } => {
                (Load::None, ra, rb, 4, None, false)
            }
            I::Stfdx { ra, rb, .. } | I::Stfdux { ra, rb, .. } => {
                (Load::None, ra, rb, 8, None, false)
            }
            _ => return None,
        };
        Some(Self {
            ra,
            rb,
            access: StackAccess {
                load,
                parts: vec![Part {
                    slot: (0, width),
                    gpr,
                    shift: 0,
                }],
                moves_r1: None,
            },
            reversed,
        })
    }
}

impl StackAccess {
    /// The access of `decoded`, or `None` for a word that makes no load
    /// or store at a constant offset from r1.
    pub(super) fn of(decoded: &PpuInstruction) -> Option<Self> {
        Self::displaced(decoded).and_then(|(ra, access)| (ra == 1).then_some(access))
    }

    /// The access of `decoded` with the GPR that its EA adds a constant
    /// to, or `None` for a word that makes no such load or store.
    ///
    /// The slot of each part is at its offset from that GPR. RA = 0 stands
    /// for the value 0.
    ///
    /// [PPC-Book1 p:33 s:3.3.2] A load writes RT, and its update form also writes the EA into RA.
    /// [PPC-Book1 p:36 s:3.3.2] `lha` loads the halfword at EA and extends its sign into RT.
    /// [PPC-Book1 p:38 s:3.3.2] `lwa` loads the word at EA and extends its sign into RT.
    /// [PPC-Book1 p:40 s:3.3.3] A store writes no GPR, and its update form writes the EA into RA.
    /// [PPC-Book1 p:46 s:3.3.5] `lmw` and `stmw` load or store the low-order words of the GPRs from RT or RS through 31.
    /// [PPC-Book1 p:104 s:4.6.2] `lfs` loads the word at EA = (RA|0) + D, converted to double format, into FRT.
    /// [PPC-Book1 p:105 s:4.6.2] `lfd` loads the doubleword at EA = (RA|0) + D into FRT.
    /// [PPC-Book1 p:104 s:4.6.2] `lfsu` loads an FPR and places the EA into RA.
    /// [PPC-Book1 p:105 s:4.6.2] `lfdu` loads an FPR and places the EA into RA.
    /// [PPC-Book1 p:107 s:4.6.3] `stfs` stores a word at EA.
    /// [PPC-Book1 p:108 s:4.6.3] `stfd` stores a doubleword at EA.
    ///
    /// An indexed floating-point load or store with RA at 0 and RB at 1
    /// has EA = (r1), so the result names r1 for it, with its slot at 0.
    ///
    /// [PPC-Book1 p:104 s:4.6.2] `lfsx` loads the word at EA = (RA|0) + (RB) into FRT.
    /// [PPC-Book1 p:105 s:4.6.2] `lfdx` loads the doubleword at EA = (RA|0) + (RB) into FRT.
    /// [PPC-Book1 p:107 s:4.6.3] `stfsx` stores FRS in single format into the word at EA = (RA|0) + (RB).
    /// [PPC-Book1 p:108 s:4.6.3] `stfdx` stores FRS into the doubleword at EA = (RA|0) + (RB).
    /// [PPC-Book1 p:109 s:4.6.3] `stfiwx` stores FRS 32:63 into the word at EA = (RA|0) + (RB).
    pub(super) fn displaced(decoded: &PpuInstruction) -> Option<(u8, Self)> {
        use PpuInstruction as I;
        let (load, ra, imm, width, gpr, update) = match *decoded {
            I::Lbz { rt, ra, imm } => (Load::Zero, ra, imm, 1, Some(rt), false),
            I::Lbzu { rt, ra, imm } => (Load::Zero, ra, imm, 1, Some(rt), true),
            I::Lhz { rt, ra, imm } => (Load::Zero, ra, imm, 2, Some(rt), false),
            I::Lhzu { rt, ra, imm } => (Load::Zero, ra, imm, 2, Some(rt), true),
            I::Lha { rt, ra, imm } => (Load::Sign, ra, imm, 2, Some(rt), false),
            I::Lhau { rt, ra, imm } => (Load::Sign, ra, imm, 2, Some(rt), true),
            I::Lwz { rt, ra, imm } => (Load::Zero, ra, imm, 4, Some(rt), false),
            I::Lwzu { rt, ra, imm } => (Load::Zero, ra, imm, 4, Some(rt), true),
            I::Lwa { rt, ra, imm } => (Load::Sign, ra, imm, 4, Some(rt), false),
            I::Ld { rt, ra, imm } => (Load::Zero, ra, imm, 8, Some(rt), false),
            I::Ldu { rt, ra, imm } => (Load::Zero, ra, imm, 8, Some(rt), true),
            I::Lfs { ra, imm, .. } => (Load::Zero, ra, imm, 4, None, false),
            I::Lfsu { ra, imm, .. } => (Load::Zero, ra, imm, 4, None, true),
            I::Lfd { ra, imm, .. } => (Load::Zero, ra, imm, 8, None, false),
            I::Lfdu { ra, imm, .. } => (Load::Zero, ra, imm, 8, None, true),
            I::Stb { rs, ra, imm } => (Load::None, ra, imm, 1, Some(rs), false),
            I::Stbu { rs, ra, imm } => (Load::None, ra, imm, 1, Some(rs), true),
            I::Sth { rs, ra, imm } => (Load::None, ra, imm, 2, Some(rs), false),
            I::Sthu { rs, ra, imm } => (Load::None, ra, imm, 2, Some(rs), true),
            I::Stw { rs, ra, imm } => (Load::None, ra, imm, 4, Some(rs), false),
            I::Stwu { rs, ra, imm } => (Load::None, ra, imm, 4, Some(rs), true),
            I::Std { rs, ra, imm } => (Load::None, ra, imm, 8, Some(rs), false),
            I::Stdu { rs, ra, imm } => (Load::None, ra, imm, 8, Some(rs), true),
            I::Stfs { ra, imm, .. } => (Load::None, ra, imm, 4, None, false),
            I::Stfsu { ra, imm, .. } => (Load::None, ra, imm, 4, None, true),
            I::Stfd { ra, imm, .. } => (Load::None, ra, imm, 8, None, false),
            I::Stfdu { ra, imm, .. } => (Load::None, ra, imm, 8, None, true),
            I::Lfsx { ra: 0, rb: 1, .. } => (Load::Zero, 1, 0, 4, None, false),
            I::Lfdx { ra: 0, rb: 1, .. } => (Load::Zero, 1, 0, 8, None, false),
            I::Stfsx { ra: 0, rb: 1, .. } | I::Stfiwx { ra: 0, rb: 1, .. } => {
                (Load::None, 1, 0, 4, None, false)
            }
            I::Stfdx { ra: 0, rb: 1, .. } => (Load::None, 1, 0, 8, None, false),
            I::Lmw { rt, ra, imm } => return Self::multiple(Load::Zero, rt, ra, imm),
            I::Stmw { rs, ra, imm } => return Self::multiple(Load::None, rs, ra, imm),
            I::Lswi { rt, ra, nb } => return Self::string(Load::Zero, rt, ra, nb),
            I::Stswi { rs, ra, nb } => return Self::string(Load::None, rs, ra, nb),
            I::PpePrivileged { raw } => return Self::quadword(raw),
            _ => return None,
        };
        let offset = i64::from(imm);
        let access = Self {
            load,
            parts: vec![Part {
                slot: (offset, width),
                gpr,
                shift: 0,
            }],
            moves_r1: update.then_some(offset),
        };
        Some((ra, access))
    }

    /// The access of an `lmw` or an `stmw` of the GPRs from `first`
    /// through 31 at `imm` from RA.
    fn multiple(load: Load, first: u8, ra: u8, imm: i16) -> Option<(u8, Self)> {
        let access = Self {
            load,
            parts: (first..32)
                .map(|gpr| Part {
                    slot: (i64::from(imm) + 4 * i64::from(gpr - first), 4),
                    gpr: Some(gpr),
                    shift: 0,
                })
                .collect(),
            moves_r1: None,
        };
        Some((ra, access))
    }

    /// The access of the `lq` or the `stq` `raw`, or `None` for any other
    /// privileged word.
    ///
    /// The word moves two doublewords: RT or RS at the EA, and the next
    /// GPR at the EA plus 8. The PPE does not implement either word, but
    /// its error handler can emulate it, so the flow follows both.
    ///
    /// [PPC-Book3 p:92 s:8.4] `lq` (primary opcode 56) loads the quadword at EA = (RA|0) + EXTS(DQ || 0b0000) into RT and RT+1, and `stq` (primary opcode 62, XO 2) stores RS and RS+1 at EA = (RA|0) + EXTS(DS || 0b00).
    /// [CBE-Handbook p:738 s:A.2.3.2] The optional Book III words that the PPE implements are `tlbie`, `tlbiel`, `tlbsync` and `mtmsr`.
    fn quadword(raw: u32) -> Option<(u8, Self)> {
        let (load, offset) = match (raw >> 26, raw & 3) {
            (56, _) => (Load::Zero, (raw & 0xFFF0) as u16 as i16),
            (62, 2) => (Load::None, (raw & 0xFFFC) as u16 as i16),
            _ => return None,
        };
        let first = ((raw >> 21) & 0x1F) as u8;
        let ra = ((raw >> 16) & 0x1F) as u8;
        let access = Self {
            load,
            parts: (0..2u8)
                .map(|n| Part {
                    slot: (i64::from(offset) + 8 * i64::from(n), 8),
                    gpr: Some((first + n) % 32),
                    shift: 0,
                })
                .collect(),
            moves_r1: None,
        };
        Some((ra, access))
    }

    /// The access of an `lswi` or an `stswi` of `nb` bytes from the GPRs
    /// from `first` up at 0 from RA.
    ///
    /// Each GPR takes four bytes, and the last GPR can take fewer. A GPR
    /// moves the high-order bytes of its low-order word, from the left.
    ///
    /// [PPC-Book1 p:48 s:3.3.6] `lswi` loads n bytes from EA = (RA|0) into the low-order words of RT onward, left to right, with GPR 0 after GPR 31, and sets the high-order word and the unfilled bytes to 0.
    /// [PPC-Book1 p:49 s:3.3.6] `stswi` stores n bytes from the low-order words of RS onward, left to right, to EA = (RA|0).
    fn string(load: Load, first: u8, ra: u8, nb: u8) -> Option<(u8, Self)> {
        let bytes = if nb == 0 { 32 } else { u32::from(nb) };
        let access = Self {
            load,
            parts: (0..bytes.div_ceil(4))
                .map(|n| {
                    let width = (bytes - 4 * n).min(4);
                    Part {
                        slot: (i64::from(4 * n), width as u8),
                        gpr: Some(((u32::from(first) + n) % 32) as u8),
                        shift: 8 * (4 - width),
                    }
                })
                .collect(),
            moves_r1: None,
        };
        Some((ra, access))
    }
}
