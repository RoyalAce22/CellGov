//! The blocks of the address allocator from which lv1 gives the
//! partition's DMA regions of devices 0, 1 and 2 of bus 1, and the search
//! that places a region in them.
//!
//! [`dma_region`](super) gives the path from the call to the allocator of
//! each device. The search takes the first fit in list order, and it
//! never tries the gap before the head entry of a block. When no block
//! fits, the search adds a new block at the tail of the list and places
//! the region at the block's start. After boot, the entries of each block
//! are the regions of [`GAME_OS_DMA_REGIONS`] that lie in the block, in
//! offset order ([`DMA_ENTRIES_CAPTURE`]).
//!
//! Facts: `topic:lv1.device_bus.dma_block_list`, `topic:lv1.device_bus.dma_block_search`,
//! `topic:lv1.device_bus.a_new_dma_block`, `lv1.device_bus.dma_bus_address.1`.
//!
//! [`GAME_OS_DMA_REGIONS`]: super::GAME_OS_DMA_REGIONS

use super::STORAGE_DMA_ALLOCATORS;

/// The address allocator of the partition's DMA regions of one device.
///
/// Facts: `topic:lv1.device_bus.a_new_dma_block`, `lv1.device_bus.dma_bus_address.1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DmaAllocator {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The bus id.
    pub bus: u64,
    /// The device id on the bus.
    pub device: u64,
    /// The start of the allocator's first range, from which the
    /// partition's new blocks take their segments.
    pub range_base: u64,
    /// The size of the first range.
    pub range_size: u64,
    /// The sum of the pool's words at +168 and +176, which the address
    /// step subtracts.
    pub pool_base: u64,
    /// The allocator's word at +48, by which the method at +16 multiplies
    /// the size of a new block.
    pub block_scale: u64,
}

impl DmaAllocator {
    /// The bus address of the found address `address`.
    pub const fn bus_address(&self, address: u64) -> u64 {
        address
            .wrapping_sub(self.pool_base)
            .wrapping_add(DMA_BUS_OFFSET)
    }

    /// The segments of the first range, `[first, end)`.
    ///
    /// The segment pick caps the end at [`DMA_SEGMENT_END_MAX`]
    /// [OFW-4.93 lv1 a:0x2D9680-0x2D9690] [OFW-4.93 lv1 a:0x2D9858].
    pub fn segments(&self) -> std::ops::Range<u64> {
        let first = self.range_base >> DMA_SEGMENT_SHIFT;
        let end = (self.range_base + self.range_size) >> DMA_SEGMENT_SHIFT;
        first..end.min(DMA_SEGMENT_END_MAX)
    }
}

/// The allocator of each device of bus 1 whose partition calls lv1
/// answers.
///
/// The first ranges come from the allocator's own setup in lv1
/// [OFW-4.93 lv1 a:0x22CD9C-0x22CDAC] [OFW-4.93 lv1 a:0x22CDE4-0x22CDF8]
/// [OFW-4.93 lv1 a:0x22CDFC-0x22CE10]. The capture
/// [`DMA_SEGMENTS_CAPTURE`](super::DMA_SEGMENTS_CAPTURE) reads the pool's
/// two words and the word at +48 of each allocator.
pub const DMA_ALLOCATORS: &[DmaAllocator] = &[
    DmaAllocator {
        firmware: "4.93",
        bus: 1,
        device: 0,
        range_base: 0x1_4000_0000,
        range_size: 0x4000_0000,
        pool_base: 0x1_0000_0000,
        block_scale: 0,
    },
    DmaAllocator {
        firmware: "4.93",
        bus: 1,
        device: 1,
        range_base: 0x4_4000_0000,
        range_size: 0x4000_0000,
        pool_base: 0x4_0000_0000,
        block_scale: 0x80,
    },
    DmaAllocator {
        firmware: "4.93",
        bus: 1,
        device: 2,
        range_base: 0x5_4000_0000,
        range_size: 0x4000_0000,
        pool_base: 0x5_0000_0000,
        block_scale: 0x80,
    },
];

/// A bus address and its found address lie at the same offset of an I/O
/// segment.
const _: () = {
    assert!(DMA_BUS_OFFSET.is_multiple_of(DMA_BLOCK_SIZE_MAX));
    let mut index = 0;
    while index < DMA_ALLOCATORS.len() {
        assert!(DMA_ALLOCATORS[index]
            .pool_base
            .is_multiple_of(DMA_BLOCK_SIZE_MAX));
        index += 1;
    }
    let mut index = 0;
    while index < STORAGE_DMA_ALLOCATORS.len() {
        assert!(STORAGE_DMA_ALLOCATORS[index]
            .pool_base
            .is_multiple_of(DMA_BLOCK_SIZE_MAX));
        index += 1;
    }
};

/// The allocator of device `device` of bus `bus` at `firmware`, if
/// [`DMA_ALLOCATORS`] or [`STORAGE_DMA_ALLOCATORS`] holds it.
pub fn dma_allocator(firmware: &str, bus: u64, device: u64) -> Option<&'static DmaAllocator> {
    DMA_ALLOCATORS
        .iter()
        .chain(STORAGE_DMA_ALLOCATORS)
        .find(|allocator| {
            allocator.firmware == firmware && allocator.bus == bus && allocator.device == device
        })
}

/// The [`DmaAllocator::block_scale`] of the first row of `allocators` for
/// device `device` of bus `bus`.
const fn scale_in(allocators: &[DmaAllocator], bus: u64, device: u64) -> Option<u64> {
    let mut index = 0;
    while index < allocators.len() {
        let allocator = &allocators[index];
        if allocator.bus == bus && allocator.device == device {
            return Some(allocator.block_scale);
        }
        index += 1;
    }
    None
}

/// The [`DmaAllocator::block_scale`] of device `device` of bus `bus`, or
/// `None` for a device with no allocator row.
///
/// Every row of one device has one scale, so the call needs no firmware
/// version.
pub const fn dma_block_scale(bus: u64, device: u64) -> Option<u64> {
    match scale_in(DMA_ALLOCATORS, bus, device) {
        Some(scale) => Some(scale),
        None => scale_in(STORAGE_DMA_ALLOCATORS, bus, device),
    }
}

/// Whether each row of `allocators` has the scale that [`dma_block_scale`]
/// gives for its device.
const fn scales_agree(allocators: &[DmaAllocator]) -> bool {
    let mut index = 0;
    while index < allocators.len() {
        let allocator = &allocators[index];
        if !matches!(
            dma_block_scale(allocator.bus, allocator.device),
            Some(scale) if scale == allocator.block_scale
        ) {
            return false;
        }
        index += 1;
    }
    true
}

const _: () = assert!(scales_agree(DMA_ALLOCATORS) && scales_agree(STORAGE_DMA_ALLOCATORS));

/// The bus address that the address step adds
/// [OFW-4.93 lv1 a:0x22D6B8-0x22D6F0].
pub const DMA_BUS_OFFSET: u64 = 0x8000_0000;

/// The shift of an I/O segment's index in its address
/// [OFW-4.93 lv1 a:0x2DA44C-0x2DA460].
pub const DMA_SEGMENT_SHIFT: u32 = 28;

/// The end at which the segment pick caps a range
/// [OFW-4.93 lv1 a:0x2D9680-0x2D9684].
pub const DMA_SEGMENT_END_MAX: u64 = 0x80;

/// The size of one I/O segment, the largest stride that the method at +16
/// gives [OFW-4.93 lv1 a:0x22A4AC-0x22A4B4] [OFW-4.93 lv1 a:0x22A518-0x22A520].
pub const DMA_BLOCK_SIZE_MAX: u64 = 1 << DMA_SEGMENT_SHIFT;

/// The page size of the page shift `page_shift`: 4 KB, 64 KB, 1 MB or
/// 16 MB, and 4 KB for another shift [OFW-4.93 lv1 a:0x22A460-0x22A48C].
pub const fn dma_page_size(page_shift: u64) -> u64 {
    match page_shift {
        16 | 20 | 24 => 1 << page_shift,
        _ => 1 << 12,
    }
}

/// Gives the DMA block size within one I/O segment for a request rounded to `size`.
///
/// For a request smaller than one segment, the block is at least one page.
/// A nonzero `scale`, the allocator's [`DmaAllocator::block_scale`], multiplies its size up to
/// [`DMA_BLOCK_SIZE_MAX`]. This rule applies to a block whose owner key is not 1
/// [OFW-4.93 lv1 a:0x22A424-0x22A428].
///
/// If the request exceeds [`DMA_BLOCK_SIZE_MAX`], it needs multiple segments and returns `None`.
/// If the request equals that limit, it gets one whole segment regardless of `scale`.
///
/// Facts: `topic:lv1.device_bus.a_new_dma_block`.
pub const fn dma_block_size(size: u64, page_shift: u64, scale: u64) -> Option<u64> {
    if size > DMA_BLOCK_SIZE_MAX {
        return None;
    }
    if size == DMA_BLOCK_SIZE_MAX {
        return Some(DMA_BLOCK_SIZE_MAX);
    }
    let page = dma_page_size(page_shift);
    let unit = if size > page { size } else { page };
    if scale == 0 {
        return Some(unit);
    }
    // lv1's `mulld` keeps the low 64 bits of the product.
    let scaled = unit.wrapping_mul(scale);
    Some(if scaled > DMA_BLOCK_SIZE_MAX {
        DMA_BLOCK_SIZE_MAX
    } else {
        scaled
    })
}

/// The console capture of the entries of the blocks of the address
/// allocators of devices 0, 1 and 2 of bus 1.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const DMA_ENTRIES_CAPTURE: &str = "lv1_device_dma_entries";

#[cfg(test)]
#[path = "tests/dma_block_scale_tests.rs"]
mod scale_tests;
