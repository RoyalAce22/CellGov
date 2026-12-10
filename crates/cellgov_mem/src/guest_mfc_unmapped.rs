//! The MFC-unmapped spans: bytes of the regions that an SPU's MFC does
//! not translate.
//!
//! The MFC and the PPU see the segments of a program in different ways.
//! The loader records the pages of each program segment that carries
//! neither SPU flag, and the MFC refuses a transfer that reaches one of
//! them as a data-segment fault. A unit's own loads and stores, and the
//! commit pipeline, do not read the spans.
//!
//! The spans are not guest state: only the loaders change them, so the
//! content hash leaves them out.

use super::read_only::merge_span;
use super::GuestMemory;

impl GuestMemory {
    /// Record `[base, base + len)` as a span that the MFC does not
    /// translate. A span that overlaps or touches a recorded one merges
    /// with it.
    pub fn declare_mfc_unmapped(&mut self, base: u64, len: u64) {
        merge_span(&mut self.mfc_unmapped_spans, base, len);
    }

    /// The recorded MFC-unmapped spans, in address order, none touching
    /// another.
    pub fn mfc_unmapped_spans(&self) -> &[(u64, u64)] {
        &self.mfc_unmapped_spans
    }

    /// The first byte of `[addr, addr + length)` that an MFC-unmapped
    /// span holds, or `None` when no span holds a byte of the range.
    pub fn mfc_unmapped_byte(&self, addr: u64, length: u64) -> Option<u64> {
        if length == 0 {
            return None;
        }
        let end = addr.saturating_add(length);
        let idx = self.mfc_unmapped_spans.partition_point(|&(_, e)| e <= addr);
        self.mfc_unmapped_spans
            .get(idx)
            .filter(|&&(start, _)| start < end)
            .map(|&(start, _)| start.max(addr))
    }
}
