//! The per-slot helpers more than one instruction family uses.

use super::lanes::{from_halfwords, from_words, halfwords, words};
use super::outcome::SpuStepOutcome;
use crate::state::SpuState;

/// Reads every source before the write, so `rt` can alias a source.
#[inline]
pub(super) fn words_n<const N: usize>(
    state: &mut SpuState,
    rt: u8,
    sources: [u8; N],
    f: impl Fn([u32; N]) -> u32,
) -> SpuStepOutcome {
    let words_of = sources.map(|r| words(state.regs[r as usize]));
    state.set_reg(
        rt as usize,
        from_words(std::array::from_fn(|i| f(words_of.map(|w| w[i])))),
    );
    SpuStepOutcome::Continue
}

#[inline]
pub(super) fn words2(
    state: &mut SpuState,
    rt: u8,
    ra: u8,
    rb: u8,
    f: impl Fn(u32, u32) -> u32,
) -> SpuStepOutcome {
    words_n(state, rt, [ra, rb], |[a, b]| f(a, b))
}

pub(super) fn low_signed(word: u32) -> i32 {
    i32::from(word as u16 as i16)
}

/// Reads every source before the write, so `rt` can alias a source.
#[inline]
pub(super) fn halfwords_n<const N: usize>(
    state: &mut SpuState,
    rt: u8,
    sources: [u8; N],
    f: impl Fn([u16; N]) -> u16,
) -> SpuStepOutcome {
    let halfwords_of = sources.map(|r| halfwords(state.regs[r as usize]));
    state.set_reg(
        rt as usize,
        from_halfwords(std::array::from_fn(|i| f(halfwords_of.map(|h| h[i])))),
    );
    SpuStepOutcome::Continue
}

#[inline]
pub(super) fn halfwords2(
    state: &mut SpuState,
    rt: u8,
    ra: u8,
    rb: u8,
    f: impl Fn(u16, u16) -> u16,
) -> SpuStepOutcome {
    halfwords_n(state, rt, [ra, rb], |[a, b]| f(a, b))
}
