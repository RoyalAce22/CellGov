//! lv1's search for the address of a DMA region, over the blocks and the
//! regions that the partition holds of one device.
//!
//! The model assumes that:
//! - each block occupies one segment;
//! - no other caller holds a segment in the device's range;
//! - lv1 holds no region in the partition's blocks.
//!
//! Facts: `topic:lv1.device_bus.bus_address_release_of_the_close_entry`,
//! `topic:lv1.device_bus.segment_give_back_of_the_close_entry`,
//! `topic:lv1.device_bus.segment_owner`, `topic:lv1.device_bus.owner_s_event_3`,
//! `topic:lv1.device_bus.dma_region_pool_of_each_device`,
//! `topic:lv1.device_bus.i_o_segments_of_the_dma_region_allocators`,
//! `topic:lv1.device_bus.dma_block_search`.

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::device_bus::{
    dma_block_scale, dma_block_size, dma_page_size, dma_pool_device, dma_region_rounded_size,
    DmaAllocator, DMA_BLOCK_SIZE_MAX, DMA_SEGMENT_SHIFT,
};

use super::DmaRegion;
use crate::answer::UnmodelledError;

/// A call of more than a segment that the search answers.
pub(crate) const FREED_POOL_LARGE: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region of more than 256 MB whose address comes from lv1's search of \
     the partition's blocks of the device, whose block of more than one I/O segment is not \
     modelled",
);

/// A call whose rounded size is 0.
///
/// lv1 can give such a call an address, and its region object keeps the size
/// of the call. That region can hold the bus addresses of other regions of
/// the device. For an address that two regions hold, lv1's lookup takes the
/// region that is first in the device's list. The state does not keep the
/// order of that list.
///
/// Facts: `topic:lv1.device_bus.dma_region_of_rounded_size_0`,
/// `topic:lv1.device_bus.dma_region_free_function_of_a_device`,
/// `topic:lv1.device_bus.order_of_the_dma_regions`.
pub(crate) const ROUNDED_SIZE_ZERO: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region whose size lv1 rounds to 0 at 64 bits, whose region of more \
     than 2^63 bytes can hold the addresses of other regions of the device, where lv1's lookup \
     depends on an order of the regions that is not modelled",
);

/// A call of more than a segment while the partition holds no region of
/// the device.
pub(crate) const EMPTY_POOL_LARGE: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region of more than 256 MB for a device while the partition holds \
     no region of the device, whose block of more than one I/O segment is not modelled",
);

/// One block of a device's address allocator that holds a region of the
/// partition.
///
/// The region that made the block gives its size and its page shift, and
/// the block keeps both after a free of that region.
///
/// Facts: `topic:lv1.device_bus.dma_block_list`, `topic:lv1.device_bus.a_new_dma_block`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DmaBlock {
    pub(crate) bus: u64,
    /// The [`dma_pool_device`] of the block's regions.
    pub(crate) device: u64,
    /// The bus address of the block's start, the first address of its
    /// segment.
    pub(crate) address: u64,
    /// The page shift of each region of the block.
    pub(crate) page_shift: u64,
    /// The block's size in bytes.
    pub(crate) size: u64,
}

impl DmaBlock {
    /// The block that lv1 makes for `region`, which needs a new one.
    ///
    /// `None` for a region that no answer gives: one of a device with no
    /// allocator row, or one of more than a segment.
    pub(crate) fn made_for(region: &DmaRegion) -> Option<Self> {
        let scale = dma_block_scale(region.bus, region.device)?;
        let size = dma_block_size(
            dma_region_rounded_size(region.size),
            region.page_shift,
            scale,
        )?;
        Some(Self {
            bus: region.bus,
            device: dma_pool_device(region.bus, region.device),
            address: region.address & !(DMA_BLOCK_SIZE_MAX - 1),
            page_shift: region.page_shift,
            size,
        })
    }

    pub(crate) fn holds(&self, region: &DmaRegion) -> bool {
        self.bus == region.bus
            && self.device == dma_pool_device(region.bus, region.device)
            && self.address == region.address & !(DMA_BLOCK_SIZE_MAX - 1)
    }
}

impl LaneValue for DmaBlock {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.bus);
        lanes.lane(2, 0, self.device);
        lanes.lane(3, 0, self.address);
        lanes.lane(4, 0, self.page_shift);
        lanes.lane(5, 0, self.size);
    }
}

/// `value` aligned up to the power of two `align`.
fn align_up(value: u64, align: u64) -> u64 {
    (value + align - 1) & !(align - 1)
}

/// The offset at which lv1's search places a region of the rounded size
/// `size` with the alignment `align` in a block of `block_size` bytes, or
/// `None` when the region does not fit.
///
/// `entries` gives the offset and the rounded size of each region of the
/// block, in offset order. The search does not try the gap before the
/// first entry.
///
/// Facts: `topic:lv1.device_bus.dma_block_search`.
fn fit(
    block_size: u64,
    mut entries: impl Iterator<Item = (u64, u64)>,
    size: u64,
    align: u64,
) -> Option<u64> {
    let mut candidate = entries
        .next()
        .map_or(0, |(offset, length)| align_up(offset + length, align));
    for (offset, length) in entries {
        if offset >= candidate && offset - candidate >= size {
            return Some(candidate);
        }
        candidate = align_up(offset + length, align);
    }
    (candidate + size <= block_size).then_some(candidate)
}

/// The bus address that lv1 gives a region of `size` bytes with pages of
/// 2^`page_shift` bytes, while the partition holds the regions `held` of
/// the device of `allocator`.
///
/// `held` is in address order, and `blocks` gives the blocks of those
/// regions in the order of lv1's list. The first block of the same page
/// shift in which the region fits takes it.
///
/// `Ok(None)` means that the region needs a new block and each segment of the
/// range holds a block, so lv1's search fails.
///
/// # Errors
///
/// - `ROUNDED_SIZE_ZERO` if the rounded size is 0.
/// - `FREED_POOL_LARGE` if the rounded size is more than a segment.
pub(crate) fn refill_address(
    allocator: &DmaAllocator,
    blocks: &[DmaBlock],
    held: &[DmaRegion],
    size: u64,
    page_shift: u64,
) -> Result<Option<u64>, UnmodelledError> {
    let rounded = dma_region_rounded_size(size);
    if rounded == 0 {
        return Err(ROUNDED_SIZE_ZERO);
    }
    if dma_block_size(rounded, page_shift, allocator.block_scale).is_none() {
        return Err(FREED_POOL_LARGE);
    }
    let align = rounded.max(dma_page_size(page_shift));
    for block in blocks.iter().filter(|block| block.page_shift == page_shift) {
        let entries = held
            .iter()
            .filter(|region| block.holds(region))
            .map(|region| {
                (
                    region.address - block.address,
                    dma_region_rounded_size(region.size),
                )
            });
        if let Some(offset) = fit(block.size, entries, rounded, align) {
            return Ok(Some(block.address + offset));
        }
    }
    Ok(allocator
        .segments()
        .map(|segment| allocator.bus_address(segment << DMA_SEGMENT_SHIFT))
        .find(|&address| blocks.iter().all(|block| block.address != address)))
}

/// Gets the bus address for the first region in an empty DMA pool.
///
/// The first allocation uses the first segment of the device's range for each supported size.
///
/// Facts: `lv1.device_bus.first_use_of_a_dma_allocator.1`, `topic:lv1.device_bus.a_new_dma_block`,
/// `topic:lv1.device_bus.i_o_segments_of_the_dma_region_allocators`.
///
/// # Errors
///
/// - `ROUNDED_SIZE_ZERO` if the rounded size is 0.
/// - `EMPTY_POOL_LARGE` if the rounded size is more than a segment.
pub(crate) fn empty_pool_address(
    allocator: &DmaAllocator,
    size: u64,
    page_shift: u64,
) -> Result<u64, UnmodelledError> {
    let rounded = dma_region_rounded_size(size);
    if rounded == 0 {
        return Err(ROUNDED_SIZE_ZERO);
    }
    if dma_block_size(rounded, page_shift, allocator.block_scale).is_none() {
        return Err(EMPTY_POOL_LARGE);
    }
    Ok(allocator.bus_address(allocator.segments().start << DMA_SEGMENT_SHIFT))
}

#[cfg(test)]
#[path = "tests/dma_pool_tests.rs"]
mod tests;
