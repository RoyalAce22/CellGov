//! The mask doublewords that lv1 reads from guest memory, as they were at the
//! time of the reader.
//!
//! A store of the partition lands in memory at the end of its step, and an
//! event of an earlier tick can come after it. That event must read the mask
//! from before the store. The runtime gives this module each store to a mask
//! doubleword, and it tells the module the tick that guest time reached. The
//! module then holds the value at that tick until the last kept store is due.
//!
//! lv1's handler on an interrupted thread reads the mask later than the event:
//! at the end of the step that the thread made already. It then sees each store
//! that the thread made before; see [`super::raise::unmasked_at`].
//!
//! These doublewords have a history:
//! - the mask doublewords of each registered interrupt state bitmap;
//! - the doubleword with the interrupt cause mask of each GPU context.
//!
//! Two stores to the same bytes can land in memory in the wrong order, as for
//! every store that a step makes ahead of another unit. When the history ends,
//! a reader gets the value that memory holds.

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_time::GuestTicks;

use super::{InterruptChange, MASK_HISTORY_SOURCE};
use crate::group::gpu::display_event::cause_mask_doublewords;
use crate::state::Hypervisor;

/// A store to one mask doubleword.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaskStore {
    /// The real address of the doubleword.
    pub address: u64,
    /// The doubleword before the store. The history ignores it for a doubleword
    /// that it already holds.
    pub before: u64,
    /// The tick at which the step of the store ended.
    pub tick: GuestTicks,
    /// The bits of the bytes that the store wrote.
    pub written: u64,
    /// The doubleword after the store. Only the `written` bits count.
    pub value: u64,
}

impl MaskStore {
    fn over(&self, old: u64) -> u64 {
        old & !self.written | self.value & self.written
    }
}

/// One doubleword with stores that guest time did not reach.
#[derive(Debug, Clone, PartialEq, Eq)]
struct KeptMask {
    /// The value at the tick that guest time reached.
    reached: u64,
    /// That tick, or `None` when guest time reached no tick since the first
    /// store. It adds no term to the state hash, because guest time reaches a
    /// tick again before each reader of a later step.
    at: Option<GuestTicks>,
    /// The later stores, by tick. Two stores of one tick keep their order.
    stores: Vec<MaskStore>,
}

/// Fields 1 and 2: the address and the value that guest time reached. Field 3:
/// the tick, the written bits and the value of each later store.
struct HashedMask<'a>(u64, &'a KeptMask);

impl LaneValue for HashedMask<'_> {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        let Self(address, mask) = self;
        lanes.lane(1, 0, *address);
        lanes.lane(2, 0, mask.reached);
        for (slot, store) in (0..).zip(&mask.stores) {
            lanes.lane(3, 3 * slot, store.tick.raw());
            lanes.lane(3, 3 * slot + 1, store.written);
            lanes.lane(3, 3 * slot + 2, store.value & store.written);
        }
    }
}

/// The mask doublewords with stores that guest time did not reach.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaskHistory {
    words: BTreeMap<u64, KeptMask>,
}

impl MaskHistory {
    /// Whether memory holds the present value of each mask.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// The real address of each doubleword that the history holds.
    pub fn addresses(&self) -> impl Iterator<Item = u64> + '_ {
        self.words.keys().copied()
    }

    /// The doubleword at the real address `address`, whose value in memory is
    /// `stored`.
    pub(crate) fn value(&self, address: u64, stored: u64) -> u64 {
        self.words.get(&address).map_or(stored, |mask| mask.reached)
    }

    /// The doubleword of [`Self::value`] for a reader at `tick`, which is not
    /// before the tick that guest time reached.
    pub(super) fn value_at(&self, address: u64, stored: u64, tick: GuestTicks) -> u64 {
        self.words.get(&address).map_or(stored, |mask| {
            let due = mask.stores.iter().take_while(|store| store.tick <= tick);
            due.fold(mask.reached, |value, store| store.over(value))
        })
    }

    /// Keeps `store` until [`Self::reach`] reaches its tick. For a doubleword
    /// whose later stores wait, a store at or before the tick that guest time
    /// reached is visible at once: a transfer can land before an event of the
    /// same tick.
    pub(super) fn keep(&mut self, store: MaskStore) {
        let mask = self.words.entry(store.address).or_insert(KeptMask {
            reached: store.before,
            at: None,
            stores: Vec::new(),
        });
        if mask.at.is_some_and(|at| store.tick <= at) {
            mask.reached = store.over(mask.reached);
            return;
        }
        let at = mask.stores.partition_point(|kept| kept.tick <= store.tick);
        mask.stores.insert(at, store);
    }

    /// Makes each store up to `tick` visible to a reader.
    pub(super) fn reach(&mut self, tick: GuestTicks) {
        for mask in self.words.values_mut() {
            let due = mask.stores.partition_point(|store| store.tick <= tick);
            for store in mask.stores.drain(..due) {
                mask.reached = store.over(mask.reached);
            }
            mask.at = Some(tick);
        }
        self.words.retain(|_, mask| !mask.stores.is_empty());
    }

    /// The sync-state terms, one object for each doubleword in address order.
    /// An empty history gives no term.
    pub(super) fn sync_term(&self) -> u128 {
        (0..)
            .zip(&self.words)
            .fold(0u128, |sum, (index, (&address, mask))| {
                let mask = HashedMask(address, mask);
                let term = lanes::value_term(MASK_HISTORY_SOURCE, index, &mask);
                sum.wrapping_add(term)
            })
    }
}

impl Hypervisor {
    /// The real address of each doubleword that holds a mask lv1 reads.
    ///
    /// A doubleword can come more than once.
    pub fn mask_doublewords(&self) -> impl Iterator<Item = u64> + '_ {
        let bitmaps = self.groups().interrupt().bitmaps();
        bitmaps
            .mask_doublewords()
            .chain(cause_mask_doublewords(self.groups().gpu()))
            .chain(bitmaps.mask_history().addresses())
    }

    /// Keeps `store` until [`Self::reach_masks`] reaches its tick. The store
    /// landed in memory already.
    pub fn keep_mask_store(&mut self, store: MaskStore) {
        self.apply_interrupt_change(InterruptChange::MaskStored(store));
    }

    /// Makes each mask store up to `tick` visible to a reader. An input of an
    /// earlier tick that follows gets these stores too. That occurs only when a
    /// scheduler chooses a unit ahead of a unit with a lower clock.
    pub fn reach_masks(&mut self, tick: GuestTicks) {
        self.apply_interrupt_change(InterruptChange::MasksReached(tick));
    }
}

#[cfg(test)]
#[path = "tests/mask_history_tests.rs"]
mod tests;
