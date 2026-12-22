//! Unmodelled spans mark real addresses of storage that CellGov does not model, such as a
//! device's MMIO registers.
//!
//! An execution unit checks [`GuestMemory::is_unmodelled`] to report an
//! unmodelled stop at an address with no backing region. A
//! [sourced word](GuestMemory::declare_sourced_word) or a
//! [register word](GuestMemory::declare_registers) can answer some accesses.
//! The memory refuses a word that uses both declarations.
//!
//! The content hash excludes the spans themselves.

use super::{GuestMemory, MemError};

impl GuestMemory {
    /// Record `[base, base + len)` as an unmodelled span. A `len` of 0
    /// records nothing.
    ///
    /// # Errors
    ///
    /// Returns one of these, and records nothing:
    /// - [`MemError::RegionOverflow`] when the span runs past the end of
    ///   the address space;
    /// - [`MemError::OverlappingRegions`] when the span overlaps a region
    ///   or a recorded span.
    pub fn declare_unmodelled(&mut self, base: u64, len: u64) -> Result<(), MemError> {
        let end = base
            .checked_add(len)
            .ok_or(MemError::RegionOverflow { base, size: len })?;
        if len == 0 {
            return Ok(());
        }
        let overlaps = |(lo, hi): (u64, u64)| lo < end && base < hi;
        let regions = self.regions.iter().map(|r| (r.base(), r.end()));
        if regions
            .chain(self.unmodelled_spans.iter().copied())
            .any(overlaps)
        {
            return Err(MemError::OverlappingRegions);
        }
        let at = self.unmodelled_spans.partition_point(|&(lo, _)| lo < base);
        self.unmodelled_spans.insert(at, (base, end));
        Ok(())
    }

    /// Whether an unmodelled span holds the byte at `addr`.
    pub fn is_unmodelled(&self, addr: u64) -> bool {
        let next = self.unmodelled_spans.partition_point(|&(lo, _)| lo <= addr);
        next.checked_sub(1)
            .is_some_and(|i| addr < self.unmodelled_spans[i].1)
    }

    /// The unmodelled spans `[start, end)`, in address order.
    pub fn unmodelled_spans(&self) -> &[(u64, u64)] {
        &self.unmodelled_spans
    }
}
