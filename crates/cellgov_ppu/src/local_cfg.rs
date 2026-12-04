//! Local control-flow helpers shared by the LV2 code scanners.
//!
//! Each scanner reads one function's words from the loaded segments and
//! follows branches only inside that word range.

use crate::instruction::PpuInstruction;
use crate::loader::{file_offset_at, LoadSegment};

/// How many words a scanner reads from one function entry.
const MAX_FUNCTION_WORDS: usize = 384;

/// Decodes up to [`MAX_FUNCTION_WORDS`] words at `target`; a word that
/// does not decode is `None`.
pub(crate) fn decode_function(
    elf: &[u8],
    segments: &[LoadSegment],
    target: u64,
) -> Option<Vec<Option<PpuInstruction>>> {
    let words = words_at(elf, segments, target, MAX_FUNCTION_WORDS)?;
    Some(decode_words(&words))
}

/// Decodes each word; a word that does not decode is `None`.
pub(crate) fn decode_words(words: &[u32]) -> Vec<Option<PpuInstruction>> {
    words
        .iter()
        .map(|word| crate::decode::decode(*word).ok())
        .collect()
}

/// Marks each word that control reaches from word 0 by local branches.
///
/// `base` is the address of word 0. A branch target outside the word
/// range ends that path. A word that does not decode falls through.
pub(crate) fn reachable(decoded: &[Option<PpuInstruction>], base: u64) -> Vec<bool> {
    let word_count = decoded.len();
    let mut reachable = vec![false; word_count];
    let mut pending = vec![0usize];
    while let Some(index) = pending.pop() {
        if index >= word_count || reachable[index] {
            continue;
        }
        reachable[index] = true;
        let (falls, target) = match decoded[index] {
            Some(PpuInstruction::B { offset, aa, link }) => {
                (link, (!link).then_some((i64::from(offset), aa)))
            }
            Some(PpuInstruction::Bc {
                bo,
                offset,
                aa,
                link,
                ..
            }) => (
                falls_through(bo, link),
                (!link).then_some((i64::from(offset), aa)),
            ),
            // [PPC-Book1 p:25 s:2.4] A conditional indirect branch falls through when its BO/BI condition is false; LK also records its return site.
            Some(
                PpuInstruction::Bclr { bo, link, .. } | PpuInstruction::Bcctr { bo, link, .. },
            ) => (falls_through(bo, link), None),
            _ => (true, None),
        };
        if falls {
            pending.push(index + 1);
        }
        if let Some((displacement, absolute)) = target {
            if let Some(target) =
                local_branch_index(base, index, displacement, absolute, word_count)
            {
                pending.push(target);
            }
        }
    }
    reachable
}

/// Up to `maximum` big-endian words from the executable segment that
/// holds `address`, stopping at the segment's file end.
///
/// Returns `None` when no executable segment holds `address`, or when
/// the file does not hold the bytes the segment claims.
pub(crate) fn words_at(
    elf: &[u8],
    segments: &[LoadSegment],
    address: u64,
    maximum: usize,
) -> Option<Vec<u32>> {
    let segment = segments.iter().find(|segment| {
        segment.executable
            && address >= segment.vaddr
            && segment
                .vaddr
                .checked_add(segment.filesz)
                .is_some_and(|end| address < end)
    })?;
    let available = segment
        .vaddr
        .checked_add(segment.filesz)?
        .checked_sub(address)? as usize;
    let count = maximum.min(available / 4);
    let offset = file_offset_at(segments, address, count.checked_mul(4)?)?;
    Some(
        elf.get(offset..offset.checked_add(count.checked_mul(4)?)?)?
            .chunks_exact(4)
            .map(|bytes| u32::from_be_bytes(bytes.try_into().expect("four-byte chunk")))
            .collect(),
    )
}

/// The `N` file bytes that back `address` in one loaded segment.
///
/// Returns `None` when no segment's file bytes hold the range, or when
/// the file is shorter than the segment claims.
pub(crate) fn read_be_at<const N: usize>(
    elf: &[u8],
    segments: &[LoadSegment],
    address: u64,
) -> Option<[u8; N]> {
    let offset = file_offset_at(segments, address, N)?;
    elf.get(offset..offset.checked_add(N)?)?.try_into().ok()
}

/// The big-endian doubleword at `address`; see [`read_be_at`].
pub(crate) fn read_u64_at(elf: &[u8], segments: &[LoadSegment], address: u64) -> Option<u64> {
    read_be_at(elf, segments, address).map(u64::from_be_bytes)
}

/// The big-endian signed word at `address`; see [`read_be_at`].
pub(crate) fn read_i32_at(elf: &[u8], segments: &[LoadSegment], address: u64) -> Option<i32> {
    read_be_at(elf, segments, address).map(i32::from_be_bytes)
}

/// The index of the last word before the second stack-frame prologue
/// (`stdu r1, -n(r1)`), or of the last word when there is none.
pub(crate) fn function_extent(decoded: &[Option<PpuInstruction>]) -> usize {
    let mut saw_prologue = false;
    for (index, instruction) in decoded.iter().enumerate() {
        if matches!(
            instruction,
            Some(PpuInstruction::Stdu {
                rs: 1,
                ra: 1,
                imm,
            }) if *imm < 0
        ) {
            if saw_prologue {
                return index.saturating_sub(1);
            }
            saw_prologue = true;
        }
    }
    decoded.len().saturating_sub(1)
}

/// The word index a branch at word `index` reaches, when the target is
/// word-aligned and below `word_count`.
///
/// `base` is the address of word 0; `absolute` is the AA bit.
pub(crate) fn local_branch_index(
    base: u64,
    index: usize,
    displacement: i64,
    absolute: bool,
    word_count: usize,
) -> Option<usize> {
    let instruction = base.checked_add(u64::try_from(index.checked_mul(4)?).ok()?)?;
    let target = if absolute {
        // [PPC-Book1 p:24 s:2.4] With AA = 1 the target is EXTS(displacement) in 64-bit mode.
        0u64.wrapping_add_signed(displacement)
    } else {
        add_signed(instruction, displacement)?
    };
    let relative = target.checked_sub(base)?;
    if relative % 4 != 0 {
        return None;
    }
    let index = usize::try_from(relative / 4).ok()?;
    (index < word_count).then_some(index)
}

/// `base + displacement`, or `None` when it leaves the u64 range.
pub(crate) fn add_signed(base: u64, displacement: i64) -> Option<u64> {
    if displacement >= 0 {
        base.checked_add(displacement as u64)
    } else {
        base.checked_sub(displacement.unsigned_abs())
    }
}

/// Whether a branch BO field ignores both CTR and the CR bit.
///
/// [PPC-Book1 p:20 s:2.4.1] BO=1z1zz is unconditional.
pub(crate) fn is_unconditional(bo: u8) -> bool {
    bo & 0b10100 == 0b10100
}

/// Whether control can reach the next word after a branch: a conditional
/// branch can fall through, and a linking branch returns there.
pub(crate) fn falls_through(bo: u8, link: bool) -> bool {
    link || !is_unconditional(bo)
}

#[cfg(test)]
#[path = "tests/local_cfg_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/local_cfg_reader_tests.rs"]
mod reader_tests;

#[cfg(test)]
#[path = "tests/local_cfg_reachable_tests.rs"]
mod reachable_tests;
