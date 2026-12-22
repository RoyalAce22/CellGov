//! Runtime inputs that the LV2 host reads during dispatch.

use std::borrow::Cow;

use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

/// Read-only runtime view for one dispatch.
pub trait Lv2Runtime {
    /// The range may run across regions that sit end to end.
    ///
    /// Return exactly `len` bytes on success. Return `None` if the range is out of bounds.
    fn read_committed(&self, addr: u64, len: usize) -> Option<Cow<'_, [u8]>>;

    /// Guest tick of the syscall. LV2 effects use this tick for commit ordering.
    fn current_tick(&self) -> GuestTicks;

    /// Read the prefix before `terminator`, excluding the terminator.
    ///
    /// Return `None` in any of these cases.
    ///
    /// - The start address is unmapped.
    /// - The first `max_len` mapped bytes contain no terminator.
    /// - The address is in a `ReservedStrict` region.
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
    /// Return `None` for a free window or when the implementation has no region model.
    /// If `addr + size` overflows, return `Some(u64::MAX)`. For a search window, the returned end must exceed `addr`.
    /// If several regions overlap, the largest end skips furthest.
    fn committed_overlap_end(&self, addr: u64, size: u64) -> Option<u64>;

    /// Read `len` bytes from `lsa` in the unit's local store. Return `None` for a unit without local storage.
    ///
    /// The caller must keep the range inside local storage. Return exactly `len` bytes on success.
    fn read_local_store(&self, unit: UnitId, lsa: u32, len: u32) -> Option<Vec<u8>> {
        let _ = (unit, lsa, len);
        None
    }
}
