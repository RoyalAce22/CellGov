//! Unsourced bytes: bytes of guest memory that a modelled write reached, with
//! a value that no source gives.
//!
//! The checked reads, the region views and the fetch spans give no value for
//! such a byte. The bytes of a [`Region`](super::Region) hold a zero under the
//! mark, so a reader that takes them must ask [`GuestMemory::unsourced_byte`].
//! A later write to the byte ends its mark.

use super::{GuestMemory, MemError};
use crate::range::ByteRange;

/// The first bytes that the content hash takes for the marks, so that no
/// mark reads as a DMA window.
const HASH_DOMAIN: &[u8] = b"unsourced bytes";

/// The write that left a byte unsourced, for the text of a stop.
///
/// The content hash leaves it out, because it changes no result of the guest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsourcedOrigin {
    /// The number of the hypercall whose answer made the write.
    pub hypercall: u64,
    /// What the call left, such as "a copy of MFC_DAR".
    pub what: &'static str,
}

impl std::fmt::Display for UnsourcedOrigin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "hypercall {} left {}", self.hypercall, self.what)
    }
}

/// Unsourced bytes `[start, end)` that one write left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct UnsourcedSpan {
    start: u64,
    end: u64,
    origin: UnsourcedOrigin,
}

impl GuestMemory {
    /// Write bytes of unknown value over `range`, for `origin`.
    ///
    /// The bytes are unsourced until a later write gives them a value. The
    /// call does everything else that [`Self::apply_commit`] does for a write
    /// over `range`.
    ///
    /// # Errors
    ///
    /// Each error of [`Self::apply_commit`], which leaves the memory as it
    /// was.
    pub fn mark_unsourced(
        &mut self,
        range: ByteRange,
        origin: UnsourcedOrigin,
    ) -> Result<(), MemError> {
        let length = range.length() as usize;
        // The regions bound the length before the call allocates it.
        self.validate_write(range, length)?;
        // One state has one hash only when the bytes under a mark are equal.
        let zeros = vec![0; length];
        self.apply_commit(range, &zeros)?;
        if range.is_empty() {
            return Ok(());
        }
        // The write ended each earlier mark in `range`.
        let (start, end) = (range.start().raw(), range.end().raw());
        let at = self.unsourced_spans.partition_point(|s| s.end <= start);
        self.unsourced_spans
            .insert(at, UnsourcedSpan { start, end, origin });
        Ok(())
    }

    /// The first unsourced byte of `[addr, addr + length)` with its origin,
    /// or `None` when the range holds none.
    pub fn unsourced_byte(&self, addr: u64, length: u64) -> Option<(u64, UnsourcedOrigin)> {
        let end = addr.saturating_add(length);
        self.unsourced_from(addr)
            .filter(|span| length != 0 && span.start < end)
            .map(|span| (span.start.max(addr), span.origin))
    }

    /// The first span of unsourced bytes that ends after `addr`.
    fn unsourced_from(&self, addr: u64) -> Option<&UnsourcedSpan> {
        let at = self.unsourced_spans.partition_point(|s| s.end <= addr);
        self.unsourced_spans.get(at)
    }

    /// End the marks of the bytes `[addr, addr + length)`.
    pub(super) fn end_unsourced(&mut self, addr: u64, length: u64) {
        if self.unsourced_byte(addr, length).is_none() {
            return;
        }
        let end = addr.saturating_add(length);
        let spans = &mut self.unsourced_spans;
        let first = spans.partition_point(|s| s.end <= addr);
        let last = spans.partition_point(|s| s.start < end);
        let before = UnsourcedSpan {
            end: addr,
            ..spans[first]
        };
        let after = UnsourcedSpan {
            start: end,
            ..spans[last - 1]
        };
        let kept = [before, after].into_iter().filter(|s| s.start < s.end);
        spans.splice(first..last, kept);
    }

    /// The part of `[start, end)` around `at` that holds no unsourced byte,
    /// or `None` when `at` is an unsourced byte.
    pub(super) fn sourced_around(&self, (start, end): (u64, u64), at: u64) -> Option<(u64, u64)> {
        let next = self.unsourced_spans.partition_point(|s| s.end <= at);
        let below = next
            .checked_sub(1)
            .map_or(start, |i| self.unsourced_spans[i].end);
        let above = self.unsourced_spans.get(next).map_or(end, |s| s.start);
        (above > at).then(|| (start.max(below), end.min(above)))
    }

    /// Feed the unsourced bytes to `hasher`, as the runs `[start, end)` that
    /// touch no other. A memory with no unsourced byte feeds nothing.
    pub(super) fn hash_unsourced(&self, hasher: &mut crate::hash::Fnv1aHasher) {
        if self.unsourced_spans.is_empty() {
            return;
        }
        hasher.write(HASH_DOMAIN);
        for run in self.unsourced_spans.chunk_by(|a, b| a.end == b.start) {
            hasher.write(&run[0].start.to_le_bytes());
            hasher.write(&run[run.len() - 1].end.to_le_bytes());
        }
    }
}

/// The first of `spans` that holds a byte of `[lo, hi)`, as `(start, end)`.
#[inline]
pub(super) fn first_hole(spans: &[UnsourcedSpan], lo: u64, hi: u64) -> Option<(u64, u64)> {
    if spans.is_empty() {
        return None;
    }
    let span = spans.get(spans.partition_point(|s| s.end <= lo))?;
    (span.start < hi).then_some((span.start, span.end))
}
