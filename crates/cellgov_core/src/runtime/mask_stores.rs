//! Gives the hypervisor each store to a mask that lv1 reads from memory.
//!
//! A store lands at the end of its step. An event of an earlier tick can come
//! after it: one that is due inside the step, or one that waits for the clock
//! of another unit. lv1 tested the mask of that earlier tick. So the runtime
//! hands over each mask store with its tick and the old value, and then the
//! tick of each input that the hypervisor gets; see
//! [`cellgov_lv1::MaskHistory`]. An event that interrupts a running thread also
//! carries the thread's clock, because lv1's handler tests the mask there; see
//! [`cellgov_lv1::RunningThread::tick`].

use cellgov_effects::Effect;
use cellgov_lv1::MaskStore;
use cellgov_mem::{be::read_u64, ByteRange, GuestAddr};
use cellgov_time::GuestTicks;

use super::commit_step::committed_store_range;
use super::spaces::AddressSpaceId;
use super::Runtime;

/// The bytes of one mask doubleword.
const DOUBLEWORD_BYTES: u64 = size_of::<u64>() as u64;

/// The bits of the doubleword at `address` that lie in `range`.
fn written_bits(address: u64, range: ByteRange) -> u64 {
    let start = range.start().raw();
    let bytes = (0..DOUBLEWORD_BYTES).filter(|&byte| {
        let at = address.checked_add(byte);
        at.is_some_and(|at| at >= start && at - start < range.length())
    });
    bytes.fold(0, |bits, byte| {
        bits | 0xFF << (8 * (DOUBLEWORD_BYTES - 1 - byte))
    })
}

impl Runtime {
    /// The masks that the batch `effects` from `space` stores to, each with its
    /// value before the batch lands. The masks are in the boot address space.
    pub(super) fn mask_stores_of(
        &self,
        space: AddressSpaceId,
        effects: &[Effect],
    ) -> Vec<MaskStore> {
        if space != AddressSpaceId::BOOT {
            return Vec::new();
        }
        let mut stores: Vec<MaskStore> = Vec::new();
        for address in self.hypervisor.mask_doublewords() {
            let ranges = effects.iter().filter_map(committed_store_range);
            let written = ranges.fold(0, |bits, range| bits | written_bits(address, range));
            if written == 0 || stores.iter().any(|store| store.address == address) {
                continue;
            }
            if let Some(before) = self.mask_in_memory(address) {
                stores.push(MaskStore {
                    address,
                    before,
                    tick: self.time,
                    written,
                    value: before,
                });
            }
        }
        stores
    }

    /// The doubleword at the real address `address`, as memory holds it now.
    fn mask_in_memory(&self, address: u64) -> Option<u64> {
        let range = ByteRange::new(GuestAddr::new(address), DOUBLEWORD_BYTES)?;
        Some(read_u64(&self.memory.read(range)?, 0))
    }

    /// Gives the hypervisor the `stores` of a batch that landed.
    ///
    /// # Panics
    ///
    /// Panics in a debug build when memory gives no value for a mask that it
    /// gave before the batch.
    pub(super) fn keep_mask_stores(&mut self, stores: Vec<MaskStore>) {
        for store in stores {
            let value = self.mask_in_memory(store.address);
            debug_assert!(
                value.is_some(),
                "the batch made the mask at {:#x} unreadable, so its history keeps the old value",
                store.address
            );
            let value = value.unwrap_or(store.value);
            self.hypervisor
                .keep_mask_store(MaskStore { value, ..store });
        }
    }

    /// Gives the hypervisor a host write of `range` that landed at the runtime's
    /// time, for each mask with a store that guest time did not reach. A reader
    /// of any other mask gets the write from memory.
    pub(super) fn keep_host_mask_write(&mut self, space: AddressSpaceId, range: ByteRange) {
        if space != AddressSpaceId::BOOT || self.holds_no_mask_store() {
            return;
        }
        let bitmaps = self.hypervisor.groups().interrupt().bitmaps();
        let kept: Vec<u64> = bitmaps.mask_history().addresses().collect();
        for address in kept {
            let written = written_bits(address, range);
            if let (true, Some(value)) = (written != 0, self.mask_in_memory(address)) {
                self.hypervisor.keep_mask_store(MaskStore {
                    address,
                    before: value,
                    tick: self.time,
                    written,
                    value,
                });
            }
        }
    }

    /// Whether each mask in memory is the mask of each later reader.
    pub(super) fn holds_no_mask_store(&self) -> bool {
        let bitmaps = self.hypervisor.groups().interrupt().bitmaps();
        bitmaps.mask_history().is_empty()
    }

    /// Tells the hypervisor that no input before `tick` can follow.
    pub(super) fn reach_masks(&mut self, tick: GuestTicks) {
        if !self.holds_no_mask_store() {
            self.hypervisor.reach_masks(tick);
        }
    }

    /// [`Self::reach_masks`] for `tick`, the clock of the unit that the scheduler
    /// chose.
    ///
    /// # Panics
    ///
    /// Panics in a debug build when a mask store waits and a runnable clock is
    /// before `tick`. [`crate::LowestClockScheduler`] never makes such a choice.
    pub(super) fn reach_masks_of_choice(&mut self, tick: GuestTicks) {
        debug_assert!(
            self.holds_no_mask_store()
                || (self.registry.lowest_runnable_clock()).is_none_or(|lowest| tick <= lowest),
            "the scheduler chose a unit at tick {} ahead of a lower clock while a mask store \
             waits, so an event between the two reads a mask of a later tick",
            tick.raw()
        );
        self.reach_masks(tick);
    }

    /// [`Self::reach_masks`] for the runtime's time, unless a runnable clock is
    /// before it. The caller syncs the unit clocks first.
    pub(super) fn reach_masks_of_commit(&mut self) {
        if !self.holds_no_mask_store() && !self.a_clock_is_behind() {
            self.hypervisor.reach_masks(self.time);
        }
    }
}
