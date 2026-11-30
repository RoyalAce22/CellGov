//! The loops whose count of passes the scan proves: a CTR loop that a
//! constant count enters.
//!
//! A counted loop is a run of words in one segment, in this order:
//!
//! - `li rX,N` with N from 1, then words that do not write rX;
//! - `mtctr rX`, then words that do not write CTR, up to the head;
//! - the body, from the head, of words that fall through to the next
//!   word and write no CTR;
//! - a `bdnz` to the head, which ends the body.
//!
//! Only the `bdnz` branches to the head, and only a fall-through enters
//! each word after the `li`. So CTR is N at the head on the first pass,
//! and the body runs at most N times.
//!
//! A GPR that the body writes only with one `addi` or `addis` of itself
//! takes that step at most once on each pass. So from a value `e` that it
//! holds at the loop entry, it holds only `e + j * step`, with `j` from 0
//! to N, at the head, in the body and after the loop.
//!
//! [PPC-Book1 p:20 s:2.4.1] BO 1a00t decrements CTR, then branches if the decremented CTR M:63 is not 0.
//! [PPC-Book1 p:24 s:2.4] `b` and `bc` reach CIA + EXTS(displacement), or EXTS(displacement) when AA = 1.
//! [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
//! [PPC-Book1 p:51 s:3.3.8] `addi` and `addis` add EXTS(SI) or EXTS(SI || 0x0000) to RA, or to 0 when RA is 0.

use super::constants::{ends_path, gpr_bit};
use crate::caller_census::written_gprs;
use crate::hypercall_cfg::branch_target;
use crate::instruction::PpuInstruction;

/// The most words that the scan reads from the head to the `bdnz`, and
/// from the head back to the `li`.
const MOST_WORDS: usize = 64;

/// A counted loop, by the index of its words in their segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CountedLoop {
    /// The word after the `li`. Only a fall-through enters it and each
    /// word after it, up to the `bdnz`.
    pub(super) first: usize,
    /// The `bdnz`.
    pub(super) back: usize,
    /// The count N that the `li` gives.
    pub(super) passes: u32,
    /// The add of each GPR that the body steps once on each pass.
    adds: Vec<CountedAdd>,
}

/// The one write of a GPR in the body of a counted loop: an add of a
/// constant step to the GPR itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CountedAdd {
    pub(super) gpr: u8,
    pub(super) step: i64,
    /// The address of the add.
    pub(super) at: u64,
}

impl CountedLoop {
    /// The counted loop whose head is the word `head` of the segment
    /// `words` at `vaddr`, or `None`.
    ///
    /// `plain` tells whether only a fall-through enters a word of the
    /// segment. The caller checks that only the `bdnz` branches to the
    /// head.
    pub(super) fn at(
        words: &[u32],
        vaddr: u64,
        head: usize,
        plain: impl Fn(usize) -> bool,
    ) -> Option<Self> {
        let address = |word: usize| vaddr.wrapping_add((word as u64) * 4);
        let back = (head..words.len())
            .take(MOST_WORDS)
            .find(|&word| !runs_straight(words[word]))?;
        if !is_bdnz_to(words[back], address(back), address(head)) || !(head + 1..=back).all(&plain)
        {
            return None;
        }
        let adds = body_adds(&words[head..back], address(head));
        if adds.is_empty() {
            return None;
        }
        let (first, passes) = count_before(words, head, &plain)?;
        Some(Self {
            first,
            back,
            passes,
            adds,
        })
    }

    /// The add of `gpr` in the body, when the body steps it once on each
    /// pass.
    pub(super) fn add(&self, gpr: u8) -> Option<CountedAdd> {
        self.adds.iter().find(|add| add.gpr == gpr).copied()
    }

    /// The add of each GPR that the body steps once on each pass.
    pub(super) fn adds(&self) -> &[CountedAdd] {
        &self.adds
    }
}

/// Whether the word `raw` falls through to the next word on each path,
/// writes no CTR and causes no interrupt that the program asks for.
fn runs_straight(raw: u32) -> bool {
    use PpuInstruction as I;
    let Ok(decoded) = crate::decode::decode(raw) else {
        return false;
    };
    !ends_path(raw)
        && !matches!(
            decoded,
            I::B { .. }
                | I::Bc { .. }
                | I::Bclr { .. }
                | I::Bcctr { .. }
                | I::Sc { .. }
                | I::PpePrivileged { .. }
                | I::Mtctr { .. }
                | I::Tw { .. }
                | I::Td { .. }
                | I::Twi { .. }
                | I::Tdi { .. }
        )
}

/// Whether `raw` at `address` is a `bdnz` to `head`: a `bc` that ignores
/// the CR bit, decrements CTR, branches while CTR is not 0, and sets no LR.
fn is_bdnz_to(raw: u32, address: u64, head: u64) -> bool {
    match crate::decode::decode(raw) {
        Ok(PpuInstruction::Bc {
            bo,
            offset,
            aa: false,
            link: false,
            ..
        }) => bo & 0b10110 == 0b10000 && branch_target(address, i64::from(offset), false) == head,
        _ => false,
    }
}

/// The add of each GPR that the words `body`, from `base`, write only once,
/// with an `addi` or `addis` of the GPR itself and a step other than 0.
fn body_adds(body: &[u32], base: u64) -> Vec<CountedAdd> {
    let mut writes = [0u32; 32];
    let mut adds: [Option<CountedAdd>; 32] = [None; 32];
    for (word, &raw) in body.iter().enumerate() {
        let Ok(decoded) = crate::decode::decode(raw) else {
            continue;
        };
        let written = written_gprs(&decoded);
        for (gpr, count) in (0u8..).zip(&mut writes) {
            if written & gpr_bit(gpr) != 0 {
                *count += 1;
            }
        }
        let (gpr, step) = match decoded {
            PpuInstruction::Addi { rt, ra, imm } if rt == ra => (rt, i64::from(imm)),
            PpuInstruction::Addis { rt, ra, imm } if rt == ra => (rt, i64::from(imm) << 16),
            _ => continue,
        };
        if gpr != 0 && step != 0 {
            adds[usize::from(gpr)] = Some(CountedAdd {
                gpr,
                step,
                at: base.wrapping_add((word as u64) * 4),
            });
        }
    }
    writes
        .iter()
        .zip(adds)
        .filter(|&(&count, _)| count == 1)
        .filter_map(|(_, add)| add)
        .collect()
}

/// The count N, from 1, when `decoded` is the `li` of N into `rx`.
fn passes_set_by(decoded: &PpuInstruction, rx: u8) -> Option<u32> {
    match *decoded {
        PpuInstruction::Addi { rt, ra: 0, imm } if rt == rx => {
            u32::try_from(imm).ok().filter(|&passes| passes > 0)
        }
        _ => None,
    }
}

/// The word after the `li` and the count N that it gives, for the words
/// before the head at `head`.
///
/// From the word before the head back, these must hold:
/// - each word up to the `mtctr` runs straight and only a fall-through
///   enters it, and the `mtctr` too;
/// - each word from the `mtctr` back to the `li` runs straight, writes no
///   rX and only a fall-through enters it;
/// - the `li` puts N, from 1, into rX.
fn count_before(
    words: &[u32],
    head: usize,
    plain: &impl Fn(usize) -> bool,
) -> Option<(usize, u32)> {
    let mut from = None;
    let mut word = head.checked_sub(1)?;
    for _ in 0..MOST_WORDS {
        let raw = *words.get(word)?;
        let decoded = crate::decode::decode(raw).ok()?;
        match from {
            Some(rx) if written_gprs(&decoded) & gpr_bit(rx) != 0 => {
                return passes_set_by(&decoded, rx).map(|passes| (word + 1, passes));
            }
            _ if !plain(word) => return None,
            None => match decoded {
                PpuInstruction::Mtctr { rs } => from = Some(rs),
                _ if runs_straight(raw) => {}
                _ => return None,
            },
            Some(_) if runs_straight(raw) => {}
            Some(_) => return None,
        }
        word = word.checked_sub(1)?;
    }
    None
}
