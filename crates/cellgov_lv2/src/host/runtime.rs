//! Runtime inputs that the LV2 host reads during dispatch.

use std::borrow::Cow;

use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

/// Read-only runtime view for one dispatch.
pub trait Lv2Runtime {
    /// Reads exactly `len` bytes of committed memory across adjacent regions if necessary.
    /// Returns `None` if the range is out of bounds.
    fn read_committed(&self, addr: u64, len: usize) -> Option<Cow<'_, [u8]>>;

    /// Reads the big-endian word at `addr` for the log. The read is not the guest's, so the trace
    /// must not get it.
    fn peek_be_u32(&self, addr: u64) -> Option<u32> {
        let word = self.read_committed(addr, 4)?;
        Some(u32::from_be_bytes(word.as_ref().try_into().ok()?))
    }

    /// Returns the syscall's guest tick. The LV2 host stamps effects with this tick for commit ordering.
    fn current_tick(&self) -> GuestTicks;

    /// Reads from `addr` to the first terminator within `max_len` bytes. The result omits the terminator.
    ///
    /// Return `None` in any of these cases.
    ///
    /// - No region covers the start address.
    /// - The first `max_len` mapped bytes contain no terminator.
    /// - The start address lies in a `ReservedStrict` region.
    fn read_committed_until(
        &self,
        addr: u64,
        max_len: usize,
        terminator: u8,
    ) -> Option<Cow<'_, [u8]>>;

    /// Check that all bytes lie in `ReadWrite` regions. The range may cross adjacent regions.
    fn writable(&self, addr: u64, len: usize) -> bool;

    /// Return the exclusive end of an intersecting region in the caller's address space.
    ///
    /// Return `None` in either case:
    ///
    /// - The window is free.
    /// - The implementation has no region model.
    ///
    /// If `addr + size` overflows, return `Some(u64::MAX)`.
    /// For a search window, return an end greater than `addr`.
    /// If several regions overlap, the largest end skips furthest.
    fn committed_overlap_end(&self, addr: u64, size: u64) -> Option<u64>;

    /// Reads `len` bytes from `lsa` in the unit's local store. Returns `None` if the unit has no local store.
    ///
    /// Keep `lsa + len` within the local store. Return exactly `len` bytes on success.
    fn read_local_store(&self, unit: UnitId, lsa: u32, len: u32) -> Option<Vec<u8>> {
        let _ = (unit, lsa, len);
        None
    }
}
