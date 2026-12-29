//! The second DMA region that lv1 makes beside each region of a storage
//! device, for the bus 1 device of storage device 0.
//!
//! The second regions of devices 2 to 4 share one address allocator. No
//! answer gives their addresses, but a full range fails a call.
//!
//! The model assumes that only these regions hold segments of the range.
//! lv1's own second regions take their segments from another range, and the
//! reference console held only the first segment of this one after boot.
//!
//! Facts: `topic:lv1.device_bus.dma_of_storage_device_2`,
//! `lv1.device_bus.dma_region_of_storage_device_4.15`,
//! `lv1.device_bus.dma_map_of_storage_device_4.24`,
//! `lv1.device_bus.dma_map_of_storage_device_4.held_second_segment`,
//! `lv1.device_bus.dma_region_pool_of_each_device.second_range_of_index_16`.

use std::collections::{BTreeMap, BTreeSet};

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::device_bus::{STORAGE_BUS, STORAGE_PAIR_DMA_ALLOCATOR};

use super::dma_pool::{self, DmaBlock};
use super::DmaRegion;
use crate::answer::UnmodelledError;

/// The second regions of the partition's storage regions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct StoragePairs {
    /// The second region of each region of a storage device, by the device
    /// and the address of the first region.
    regions: BTreeMap<(u64, u64), DmaRegion>,
    /// The blocks that hold the second regions, in the order of lv1's list.
    blocks: Vec<DmaBlock>,
}

/// One second region with the first region that it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct StoragePair {
    device: u64,
    address: u64,
    second: DmaRegion,
}

/// Fields 1 to 3: the storage device, the address of the first region and
/// the address of the second one. The two regions have the same size and
/// the same page shift.
impl LaneValue for StoragePair {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.device);
        lanes.lane(2, 0, self.address);
        lanes.lane(3, 0, self.second.address);
    }
}

impl StoragePairs {
    /// The bus address that lv1 gives the second region of a new region of
    /// `size` bytes with pages of 2^`page_shift` bytes, or `None` when the
    /// range is full.
    ///
    /// # Errors
    ///
    /// Returns the errors of [`dma_pool::empty_pool_address`] and
    /// [`dma_pool::refill_address`].
    pub(super) fn address_of_next(
        &self,
        size: u64,
        page_shift: u64,
    ) -> Result<Option<u64>, UnmodelledError> {
        let allocator = &STORAGE_PAIR_DMA_ALLOCATOR;
        if self.regions.is_empty() {
            return dma_pool::empty_pool_address(allocator, size, page_shift).map(Some);
        }
        let mut held: Vec<DmaRegion> = self.regions.values().copied().collect();
        held.sort_by_key(|region| region.address);
        dma_pool::refill_address(allocator, &self.blocks, &held, size, page_shift)
    }

    /// Adds the second region of `first`, if `first` is a region of a storage
    /// device.
    pub(super) fn add(&mut self, first: &DmaRegion) {
        if first.bus != STORAGE_BUS {
            return;
        }
        let Ok(Some(address)) = self.address_of_next(first.size, first.page_shift) else {
            debug_assert!(
                false,
                "an answered storage region has a second one: {first:?}"
            );
            return;
        };
        let second = DmaRegion {
            device: STORAGE_PAIR_DMA_ALLOCATOR.device,
            address,
            ..*first
        };
        if !self.blocks.iter().any(|block| block.holds(&second)) {
            self.blocks.extend(DmaBlock::made_for(&second));
        }
        self.regions.insert((first.device, first.address), second);
    }

    /// Keeps the second regions of the first regions in `firsts`, and the
    /// blocks that hold them.
    pub(super) fn keep(&mut self, firsts: &BTreeSet<DmaRegion>) {
        self.regions.retain(|&(device, address), second| {
            firsts.contains(&DmaRegion {
                device,
                address,
                ..*second
            })
        });
        let regions = &self.regions;
        self.blocks
            .retain(|block| regions.values().any(|region| block.holds(region)));
    }

    /// Each second region, by the device and the address of its first region.
    pub(super) fn pairs(&self) -> impl Iterator<Item = StoragePair> + '_ {
        self.regions
            .iter()
            .map(|(&(device, address), &second)| StoragePair {
                device,
                address,
                second,
            })
    }

    /// Each block that holds a second region, in the order of lv1's list.
    pub(super) fn blocks(&self) -> &[DmaBlock] {
        &self.blocks
    }
}

#[cfg(test)]
#[path = "tests/storage_pair_tests.rs"]
mod tests;
