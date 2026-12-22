//! MFC-unmapped spans mark the bytes that an SPU's MFC cannot translate.
//!
//! The loader records the pages of program segments with no SPU flags.
//! An MFC transfer that reaches a recorded span takes a data-segment fault.
//!
//! The content hash excludes these loader settings.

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
