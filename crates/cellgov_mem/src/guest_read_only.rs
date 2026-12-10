//! The read-only spans: bytes of read-write regions that a protected
//! memory refuses to write.
//!
//! A memory starts with no span and no protection. The loader records
//! the pages of each read-only segment of a program, and the boot turns
//! the protection on after its last write to them. A protected memory
//! refuses these writes to a span:
//! - a store of a unit, which sees the span as a view that refuses
//!   writes;
//! - a write through the commit pipeline;
//! - a DMA put, which the MFC refuses as a data-storage fault.
//!
//! Neither attribute is guest state: only the loaders change them, so
//! the content hash leaves them out.

use super::{GuestMemory, RegionView};

/// The label a protected memory gives a write refusal in a read-only
/// span.
pub const READ_ONLY: &str = "read_only";

impl GuestMemory {
    /// Record `[base, base + len)` as read-only, which a protected memory
    /// refuses to write. A span that overlaps or touches a recorded one
    /// merges with it.
    pub fn declare_read_only(&mut self, base: u64, len: u64) {
        merge_span(&mut self.read_only_spans, base, len);
    }

    /// The recorded read-only spans, in address order, none touching
    /// another.
    pub fn read_only_spans(&self) -> &[(u64, u64)] {
        &self.read_only_spans
    }

    /// Refuse every write to the recorded read-only spans from now on.
    pub fn protect_read_only(&mut self) {
        self.read_only_protected = true;
    }

    /// The first byte of `[addr, addr + length)` that the protection
    /// refuses to write, or `None` when the memory is not protected or no
    /// read-only span holds a byte of the range.
    pub fn read_only_byte(&self, addr: u64, length: u64) -> Option<u64> {
        if !self.read_only_protected || length == 0 {
            return None;
        }
        let end = addr.saturating_add(length);
        let idx = self.read_only_spans.partition_point(|&(_, e)| e <= addr);
        self.read_only_spans
            .get(idx)
            .filter(|&&(start, _)| start < end)
            .map(|&(start, _)| start.max(addr))
    }

    /// The pieces of `view`, with each piece in a read-only span of a
    /// protected memory refusing writes as [`READ_ONLY`], or as its
    /// region when the region already refuses them.
    pub(super) fn read_only_pieces<'a>(
        &'a self,
        view: RegionView<'a>,
    ) -> impl Iterator<Item = RegionView<'a>> + 'a {
        let spans: &[(u64, u64)] = if self.read_only_protected {
            &self.read_only_spans
        } else {
            &[]
        };
        ReadOnlyPieces {
            rest: Some(view),
            spans,
        }
    }
}

/// Merge `[base, base + len)` into `spans`, which stay sorted with no
/// two spans touching. An empty span changes nothing.
pub(super) fn merge_span(spans: &mut Vec<(u64, u64)>, base: u64, len: u64) {
    let end = base.saturating_add(len);
    if end <= base {
        return;
    }
    let first = spans.partition_point(|&(_, e)| e < base);
    let last = spans.partition_point(|&(b, _)| b <= end);
    let (lo, hi) = spans[first..last]
        .iter()
        .fold((base, end), |(lo, hi), &(b, e)| (lo.min(b), hi.max(e)));
    spans.splice(first..last, [(lo, hi)]);
}

/// The pieces of one view split at the read-only spans, in address
/// order.
struct ReadOnlyPieces<'a, 's> {
    /// The part of the view that the iterator gives next.
    rest: Option<RegionView<'a>>,
    /// The spans, sorted, none touching another.
    spans: &'s [(u64, u64)],
}

impl<'a> Iterator for ReadOnlyPieces<'a, '_> {
    type Item = RegionView<'a>;

    fn next(&mut self) -> Option<RegionView<'a>> {
        let view = self.rest.take()?;
        let (lo, hi) = (view.base, view.base + view.bytes.len() as u64);
        let Some(&(start, end)) = self.spans.iter().find(|&&(s, e)| s < hi && lo < e) else {
            return Some(view);
        };
        if lo < start {
            self.rest = Some(super::piece_of(&view, start, hi));
            return Some(super::piece_of(&view, lo, start));
        }
        let cut = end.min(hi);
        self.rest = (cut < hi).then(|| super::piece_of(&view, cut, hi));
        let piece = super::piece_of(&view, lo, cut);
        Some(RegionView {
            write_refused_by: piece.write_refused_by.or(Some(READ_ONLY)),
            ..piece
        })
    }
}
