//! Whether a constant that the code builds in a GPR can reach a branch.
//!
//! A real address is a small number, so a count, a size, an offset or a
//! mask that the code builds can equal the real address of a kernel word.
//! The bound names the real-mode words of a built constant only when the
//! constant can escape. A constant that cannot escape never gets into CTR,
//! LR, SRR0, HSRR0 or storage, so no branch reaches its value.
//!
//! The walk follows the GPRs that hold the constant forward from the word
//! that builds it. It follows fall-throughs, direct branches and direct
//! calls. A `bclr` in a followed call goes back to the word after the
//! call while the routine has not written LR. A word that builds a GPR
//! from a held GPR, as [`GprStep`] states, makes the new GPR hold the
//! constant too. The constant escapes when a held GPR reaches one of
//! these:
//! - a store of the GPR, in any form;
//! - a move of the GPR into an SPR, CR, XER or the MSR;
//! - a word that computes a value from the GPR other than by a
//!   [`GprStep`] or as the EA that an update form places into RA;
//! - a word that places bits of its EA into a VR;
//! - a trap that compares the GPR;
//! - a `popcntb` that writes the GPR: the PPE does not implement it, and
//!   the handler of its interrupt can leave the GPR as it was;
//! - a word that the walk does not follow: a call through CTR or LR, a
//!   `bcctr`, a `bclr` outside a followed call or after the routine wrote
//!   LR, an `sc`, an `rfid`, a privileged word, or a word that does not
//!   decode;
//! - an `lmw`, a load or store string word, an illegal word, or a trap
//!   that always traps; an `stmw` escapes only as a store of a held GPR;
//! - a branch target or a next word that no segment holds.
//!
//! A walk that reaches a limit takes the constant to escape, and gives
//! [`Escape::CutOff`] so that the bound can record the word. These are the
//! limits:
//! - the walk steps more than [`ESCAPE_WALK_LIMIT`] states;
//! - a followed call nests deeper than [`CALL_DEPTH`].
//!
//! A routine writes LR with an `mtlr`, a branch that links, or a call. A
//! call writes LR also in its caller, so a `bclr` of the caller after the
//! call escapes.
//!
//! A held GPR may be the base or the index of a load or a store, or an
//! operand of a compare. The walk takes these uses as no escape.
//!
//! The walk assumes that an interrupt restores each GPR it saves into the
//! same GPR. An interrupt can save a held GPR into storage on any word.
//! The rule is sound only if the kernel loads a saved GPR into CTR or LR
//! solely to restore the context that the interrupt saved.
//!
//! A load or a store through a held base or index can take a Data Storage
//! or an Alignment interrupt. The interrupt sets DAR to the EA, a value
//! computed from the constant. The rule is also sound only if the kernel
//! never moves a DAR value into CTR, LR, SRR0 or HSRR0.
//!
//! [PPC-Book3 p:67 s:5.5.3] A Data Storage interrupt sets DAR to the effective address of the storage element.
//! [PPC-Book3 p:70 s:5.5.8] An Alignment interrupt sets DAR to the effective address that the instruction computed.
//!
//! [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR, and a branch with LK = 1 sets LR to CIA + 4.
//! [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00, and `bcctr` reaches CTR0:61 || 0b00.

use std::collections::BTreeMap;

use super::constants::{gpr_bit, never_falls_through, GprStep};
use super::ctr_flow::links_to_next_word;
use super::fp_vector::address_into_vector;
use crate::caller_census::surely_written_gprs;
use crate::hypercall_cfg::{
    branch_target, direct_reach, low_word, next_words, Code, LAST_LOW_WORD,
};
use crate::instruction::PpuInstruction;
use crate::local_cfg::{falls_through, is_unconditional};

/// Most states that one walk steps before it takes the constant to
/// escape.
const ESCAPE_WALK_LIMIT: usize = 2048;

/// Most direct calls that one walk follows, one inside another.
const CALL_DEPTH: usize = 8;

/// What the walk of [`escapes`] found for one built constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Escape {
    /// No path lets the constant escape.
    Contained,
    /// A word that the walk stepped lets the constant escape.
    Escapes,
    /// The walk stopped before it ended, and took the constant to escape.
    ///
    /// The walk stops at one of these limits:
    /// - it steps more than [`ESCAPE_WALK_LIMIT`] states;
    /// - a followed call nests deeper than [`CALL_DEPTH`].
    CutOff,
}

impl Escape {
    /// Whether the bound names the real-mode words of the constant.
    pub(super) fn can_escape(self) -> bool {
        self != Self::Contained
    }
}

/// Whether the constant that the word `raw` at `address` builds in a GPR
/// can escape, as the module states.
///
/// A word that builds no constant in a GPR escapes.
pub(super) fn escapes(code: &Code, address: u64, raw: u32) -> Escape {
    let Ok(decoded) = crate::decode::decode(raw) else {
        return Escape::Escapes;
    };
    let rt = match decoded {
        PpuInstruction::Mflr { rt } => rt,
        _ => match GprStep::of(decoded) {
            Some(step) => step.rt,
            None => return Escape::Escapes,
        },
    };
    let Some(pending) = fall_through(code, address, gpr_bit(rt), &[]) else {
        return Escape::Escapes;
    };
    let mut walk = Walk {
        code,
        seen: BTreeMap::new(),
        pending,
    };
    walk.run()
}

/// A followed call: the address of the call, and whether its routine has
/// written LR since the call.
type Frame = (u64, bool);

/// A word still to step, with the GPRs that hold the constant there and
/// the followed calls, the outermost first.
type State = (u64, u32, Vec<Frame>);

/// One walk of [`escapes`].
struct Walk<'a> {
    code: &'a Code,
    /// The GPRs that held the constant at each word and call stack that
    /// the walk stepped.
    seen: BTreeMap<(u64, Vec<Frame>), u32>,
    pending: Vec<State>,
}

/// `calls` with LR written in the innermost followed call.
fn lr_written(calls: &[Frame]) -> Vec<Frame> {
    let mut calls = calls.to_vec();
    if let Some((_, written)) = calls.last_mut() {
        *written = true;
    }
    calls
}

/// The state at each word after the word at `address`, or `None` when no
/// segment holds one of these:
/// - CIA + 4;
/// - the word at 0, after the word at [`LAST_LOW_WORD`] in 32-bit mode.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, the low-order 32 bits of the 64-bit result comprise the effective address, and the effective address arithmetic wraps from 2^32 - 1 to 0.
fn fall_through(code: &Code, address: u64, held: u32, calls: &[Frame]) -> Option<Vec<State>> {
    if !address.checked_add(4).is_some_and(|next| code.holds(next)) {
        return None;
    }
    if address == LAST_LOW_WORD && !code.holds(0) {
        return None;
    }
    Some(
        next_words(address)
            .map(|next| (next, held, calls.to_vec()))
            .collect(),
    )
}

/// Where control goes after one word, as [`step`] gives it.
enum Next {
    /// The constant escapes at the word.
    Escapes,
    /// The word is a call that would nest deeper than [`CALL_DEPTH`].
    /// Control also goes to these words when the call is not taken.
    TooDeep(Vec<State>),
    /// Control goes to these words, with these held GPRs and call stacks.
    To(Vec<State>),
}

impl Walk<'_> {
    /// Steps the pending words until the constant escapes or no held GPR
    /// remains, and returns what the walk found.
    ///
    /// A call past [`CALL_DEPTH`] ends only its own path. The walk steps
    /// the other paths, and gives [`Escape::CutOff`] at the end when no
    /// path lets the constant escape.
    fn run(&mut self) -> Escape {
        let mut stepped = 0;
        let mut cut_off = false;
        while let Some((address, held, calls)) = self.pending.pop() {
            if held == 0 {
                continue;
            }
            let seen = self.seen.entry((address, calls.clone())).or_default();
            if held & !*seen == 0 {
                continue;
            }
            *seen |= held;
            stepped += 1;
            if stepped > ESCAPE_WALK_LIMIT {
                return Escape::CutOff;
            }
            let code = self.code;
            let words = real_words(code, address);
            if words.is_empty() {
                return Escape::Escapes;
            }
            for (alias, raw) in words {
                let next = step(code, alias, raw, held, &calls);
                cut_off |= matches!(next, Next::TooDeep(_));
                match next {
                    Next::Escapes => return Escape::Escapes,
                    Next::TooDeep(states) | Next::To(states) => self.pending.extend(states),
                }
            }
        }
        if cut_off {
            Escape::CutOff
        } else {
            Escape::Contained
        }
    }
}

/// Each word that the code holds at `address`, with the real address
/// that it sits at.
///
/// A word that runs in real mode goes on at the real address of its next
/// word or target, so the walk steps each word there.
fn real_words(code: &Code, address: u64) -> Vec<(u64, u32)> {
    code.real_aliases(address)
        .flat_map(|alias| code.words_at(alias).map(move |raw| (alias, raw)))
        .collect()
}

/// Where control goes after the word `raw` at `address`, which runs with
/// the held GPRs `held` and the followed calls `calls`.
fn step(code: &Code, address: u64, raw: u32, held: u32, calls: &[Frame]) -> Next {
    let Ok(decoded) = crate::decode::decode(raw) else {
        return Next::Escapes;
    };
    if let Some(next) = branch(code, address, raw, decoded, held, calls) {
        return next;
    }
    let Some(uses) = Uses::of(&decoded) else {
        return Next::Escapes;
    };
    if held & uses.escape != 0 || never_falls_through(&decoded) {
        return Next::Escapes;
    }
    let mut after = held & !surely_written_gprs(&decoded);
    if let Some((rt, sources)) = uses.step {
        if held & sources != 0 {
            after |= gpr_bit(rt);
        }
    }
    let calls = if matches!(decoded, PpuInstruction::Mtlr { .. }) {
        lr_written(calls)
    } else {
        calls.to_vec()
    };
    fall_through(code, address, after, &calls).map_or(Next::Escapes, Next::To)
}

/// Where control goes after a branch, or `None` for a word that is not a
/// branch.
///
/// A followed call puts its address on the call stack. A `bclr` that
/// does not link returns to the word after the innermost followed call,
/// when that call's routine has not written LR.
fn branch(
    code: &Code,
    address: u64,
    raw: u32,
    decoded: PpuInstruction,
    held: u32,
    calls: &[Frame],
) -> Option<Next> {
    let (bo, link, target) = match decoded {
        PpuInstruction::B { offset, aa, link } => (
            0b10100,
            link,
            Some(branch_target(address, i64::from(offset), aa)),
        ),
        PpuInstruction::Bc {
            bo,
            offset,
            aa,
            link,
            ..
        } => (
            bo,
            link,
            Some(branch_target(address, i64::from(offset), aa)),
        ),
        PpuInstruction::Bclr {
            bo, link: false, ..
        } => return Some(return_to_caller(code, address, bo, held, calls)),
        PpuInstruction::Bclr { .. } | PpuInstruction::Bcctr { .. } | PpuInstruction::Sc { .. } => {
            return Some(Next::Escapes);
        }
        _ => return None,
    };
    // A word at or below 4 GiB can run in 32-bit mode, where the branch
    // reaches the low-order 32 bits of its target.
    // [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
    let unheld = |target: u64| {
        !code.holds(target & !0b11) || (address <= LAST_LOW_WORD && !code.holds(low_word(target)))
    };
    if target.is_some_and(unheld) {
        return Some(Next::Escapes);
    }
    // A branch that links writes LR in the routine that runs it, taken or
    // not.
    let calls = if link {
        lr_written(calls)
    } else {
        calls.to_vec()
    };
    let calls_routine = link && !links_to_next_word(address, raw);
    // A call past the depth ends only its taken path: a conditional call
    // still falls through when it is not taken.
    let too_deep = calls_routine && calls.len() >= CALL_DEPTH;
    let inner = if calls_routine {
        [calls.as_slice(), &[(address, false)]].concat()
    } else {
        calls.clone()
    };
    let mut to: Vec<State> = target
        .into_iter()
        .filter(|_| !too_deep)
        .flat_map(|target| direct_reach(address, target))
        .map(|next| (next, held, inner.clone()))
        .collect();
    // A call falls through only when its branch is not taken, so the word
    // after it runs with the caller's stack.
    if falls_through(bo, link) && (!calls_routine || !is_unconditional(bo)) {
        let Some(not_taken) = fall_through(code, address, held, &calls) else {
            return Some(Next::Escapes);
        };
        to.extend(not_taken);
    }
    if too_deep {
        return Some(Next::TooDeep(to));
    }
    Some(Next::To(to))
}

/// Where control goes after the `bclr` at `address` that does not link,
/// whose BO field is `bo`.
///
/// It returns to the word after the innermost followed call, and a
/// conditional one also falls through. With no followed call, or with a
/// call whose routine wrote LR, the constant escapes.
fn return_to_caller(code: &Code, address: u64, bo: u8, held: u32, calls: &[Frame]) -> Next {
    let Some((&(call, false), outer)) = calls.split_last() else {
        return Next::Escapes;
    };
    let Some(mut to) = fall_through(code, call, held, outer) else {
        return Next::Escapes;
    };
    if !is_unconditional(bo) {
        let Some(not_taken) = fall_through(code, address, held, calls) else {
            return Next::Escapes;
        };
        to.extend(not_taken);
    }
    Next::To(to)
}

/// How a word that is not a branch reads the GPRs, for the walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Uses {
    /// The GPRs whose read lets a held value escape, as a mask with bit
    /// `n` set for GPR `n`.
    escape: u32,
    /// The GPR that the word builds from the GPRs of the mask, as a
    /// [`GprStep`] or as the EA of an update form.
    step: Option<(u8, u32)>,
}

impl Uses {
    /// The uses of `decoded`, or `None` for a word whose reads the walk
    /// does not know.
    ///
    /// A word that reads a GPR only as the base or the index of an address,
    /// or as an operand of a compare, has no escaping read.
    ///
    /// [PPC-Book1 p:33 s:3.3.2] A load with update places the EA into RA.
    /// [PPC-Book1 p:40 s:3.3.3] A store with update places the EA into RA.
    /// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr`, forms of `mtspr`, copy RS into LR or CTR.
    fn of(decoded: &PpuInstruction) -> Option<Self> {
        use PpuInstruction as I;
        let quiet = Self {
            escape: 0,
            step: None,
        };
        let escape = |escape: u32| Self { escape, step: None };
        let update = |ra: u8, sources: u32| Self {
            escape: 0,
            step: Some((ra, sources)),
        };
        if address_into_vector(decoded) != 0 {
            return Some(escape(address_into_vector(decoded)));
        }
        if let Some(step) = GprStep::of(*decoded) {
            return Some(update(step.rt, step.source.map_or(0, gpr_bit)));
        }
        Some(match *decoded {
            I::Lwz { .. }
            | I::Lbz { .. }
            | I::Lhz { .. }
            | I::Lha { .. }
            | I::Ld { .. }
            | I::Lwa { .. }
            | I::Lfs { .. }
            | I::Lfd { .. }
            | I::Stfs { .. }
            | I::Stfd { .. }
            | I::Lwzx { .. }
            | I::Lbzx { .. }
            | I::Ldx { .. }
            | I::Lhzx { .. }
            | I::Lhax { .. }
            | I::Lwax { .. }
            | I::Ldbrx { .. }
            | I::Lwbrx { .. }
            | I::Lhbrx { .. }
            | I::Ldarx { .. }
            | I::Lwarx { .. }
            | I::Lfsx { .. }
            | I::Lfdx { .. }
            | I::Stfsx { .. }
            | I::Stfdx { .. }
            | I::Stfiwx { .. }
            | I::Lvx { .. }
            | I::Lvxl { .. }
            | I::Stvx { .. }
            | I::Stvxl { .. }
            | I::Stvebx { .. }
            | I::Stvehx { .. }
            | I::Stvewx { .. }
            | I::Stvlx { .. }
            | I::Stvrx { .. }
            | I::Stvlxl { .. }
            | I::Stvrxl { .. }
            | I::Dcbz { .. }
            | I::Dcbst { .. }
            | I::Dcbf { .. }
            | I::Icbi { .. }
            | I::Dcbt { .. }
            | I::Dcbtst { .. }
            | I::Dst { .. }
            | I::Dstst { .. }
            | I::Cmpwi { .. }
            | I::Cmplwi { .. }
            | I::Cmpdi { .. }
            | I::Cmpldi { .. }
            | I::Cmpw { .. }
            | I::Cmplw { .. }
            | I::Cmpd { .. }
            | I::Cmpld { .. }
            | I::CmpwZero { .. }
            | I::CmpdZero { .. }
            | I::Mflr { .. }
            | I::Mfctr { .. }
            | I::Mfxer { .. }
            | I::Mfvrsave { .. }
            | I::Mfctrl { .. }
            | I::Mfsprg3 { .. }
            | I::Mfcr { .. }
            | I::Mfocrf { .. }
            | I::Mftb { .. }
            | I::Mftbu { .. }
            | I::Mcrf { .. }
            | I::Mcrxr { .. }
            | I::Crand { .. }
            | I::Crandc { .. }
            | I::Cror { .. }
            | I::Crorc { .. }
            | I::Crxor { .. }
            | I::Crnand { .. }
            | I::Crnor { .. }
            | I::Creqv { .. }
            | I::Fp63 { .. }
            | I::Fp59 { .. }
            | I::Vx { .. }
            | I::Va { .. }
            | I::Vxor { .. }
            | I::Vsldoi { .. }
            | I::Mfvscr { .. }
            | I::Mtvscr { .. }
            | I::Dss { .. }
            | I::Sync { .. }
            | I::Eieio
            | I::Isync
            | I::Nop => quiet,
            I::Lhau { ra, .. }
            | I::Lwzu { ra, .. }
            | I::Lbzu { ra, .. }
            | I::Lhzu { ra, .. }
            | I::Ldu { ra, .. }
            | I::Lfsu { ra, .. }
            | I::Lfdu { ra, .. }
            | I::Stfsu { ra, .. }
            | I::Stfdu { ra, .. } => update(ra, gpr_bit(ra)),
            I::Lwzux { ra, rb, .. }
            | I::Lbzux { ra, rb, .. }
            | I::Lhzux { ra, rb, .. }
            | I::Ldux { ra, rb, .. }
            | I::Lhaux { ra, rb, .. }
            | I::Lwaux { ra, rb, .. }
            | I::Lfsux { ra, rb, .. }
            | I::Lfdux { ra, rb, .. }
            | I::Stfsux { ra, rb, .. }
            | I::Stfdux { ra, rb, .. } => update(ra, gpr_bit(ra) | gpr_bit(rb)),
            I::Stw { rs, .. }
            | I::Stb { rs, .. }
            | I::Sth { rs, .. }
            | I::Std { rs, .. }
            | I::Stwx { rs, .. }
            | I::Stdx { rs, .. }
            | I::Stbx { rs, .. }
            | I::Sthx { rs, .. }
            | I::Stwbrx { rs, .. }
            | I::Sthbrx { rs, .. }
            | I::Sdbrx { rs, .. }
            | I::Stwcx { rs, .. }
            | I::Stdcx { rs, .. }
            | I::Mtlr { rs }
            | I::Mtctr { rs }
            | I::Mtxer { rs }
            | I::Mtvrsave { rs }
            | I::Mtcrf { rs, .. }
            | I::Mtocrf { rs, .. } => escape(gpr_bit(rs)),
            I::Stwu { rs, ra, .. }
            | I::Stdu { rs, ra, .. }
            | I::Stbu { rs, ra, .. }
            | I::Sthu { rs, ra, .. } => Self {
                escape: gpr_bit(rs),
                step: Some((ra, gpr_bit(ra))),
            },
            I::Stdux { rs, ra, rb }
            | I::Sthux { rs, ra, rb }
            | I::Stwux { rs, ra, rb }
            | I::Stbux { rs, ra, rb } => Self {
                escape: gpr_bit(rs),
                step: Some((ra, gpr_bit(ra) | gpr_bit(rb))),
            },
            // [PPC-Book1 p:46 s:3.3.5] `stmw` stores GPRs RS through 31.
            I::Stmw { rs, .. } => escape(u32::MAX << rs.min(31)),
            I::Tw { ra, rb, .. } | I::Td { ra, rb, .. } => escape(gpr_bit(ra) | gpr_bit(rb)),
            I::Twi { ra, .. } | I::Tdi { ra, .. } => escape(gpr_bit(ra)),
            // [CBE-Handbook p:738 s:A.2.4.1] The PPE does not implement `popcntb`.
            // [CBE-Handbook p:739 s:A.2.4.1] An attempt to execute `popcntb` causes an illegal instruction exception.
            // The handler need not write RA, so a held RA can keep the
            // constant past the word.
            I::Popcntb { ra, rs } => escape(gpr_bit(ra) | gpr_bit(rs)),
            _ => escape(super::constants::computed_from(decoded)?.1),
        })
    }
}
