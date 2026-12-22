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
//! Facts: `docs/reference/facts/lv1/device_bus.md`, sections
//! `The DMA block list`, `The DMA block search`, `A new DMA block` and
//! `The DMA bus address`.
//!
//! [`GAME_OS_DMA_REGIONS`]: super::GAME_OS_DMA_REGIONS

/// The address allocator of the partition's DMA regions of one device.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections
/// `A new DMA block` and `The DMA bus address`.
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

    /// The found address of the bus address `bus_address`.
    pub const fn found_address(&self, bus_address: u64) -> u64 {
        bus_address
            .wrapping_sub(DMA_BUS_OFFSET)
            .wrapping_add(self.pool_base)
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

/// The allocator of device `device` of bus `bus` at `firmware`, if
/// [`DMA_ALLOCATORS`] holds it.
pub fn dma_allocator(firmware: &str, bus: u64, device: u64) -> Option<&'static DmaAllocator> {
    DMA_ALLOCATORS.iter().find(|allocator| {
        allocator.firmware == firmware && allocator.bus == bus && allocator.device == device
    })
}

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

/// The size of the one-segment block that the search makes for a region
/// of the rounded size `size` with pages of 2^`page_shift` bytes, in an
/// allocator whose word at +48 is `scale`.
///
/// For an owner key other than 1 [OFW-4.93 lv1 a:0x22A424-0x22A428], the
/// method at +16 takes the larger of the size and the page size. It
/// multiplies that by a `scale` other than 0 and caps the product at
/// [`DMA_BLOCK_SIZE_MAX`] [OFW-4.93 lv1 a:0x22A460-0x22A4C4]
/// [OFW-4.93 lv1 a:0x22A4EC-0x22A4FC].
///
/// `None` if the size is above [`DMA_BLOCK_SIZE_MAX`]: the block then
/// takes more than one segment [OFW-4.93 lv1 a:0x22A42C-0x22A45C]. A size
/// of exactly [`DMA_BLOCK_SIZE_MAX`] takes the same lv1 path. It gets one
/// whole segment, and `scale` does not apply to it.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `A new DMA block`.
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
