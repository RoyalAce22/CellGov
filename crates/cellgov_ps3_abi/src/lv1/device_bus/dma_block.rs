//! The blocks of the address allocator from which lv1 gives the
//! partition's DMA regions of devices 0, 1 and 2 of bus 1, and the search
//! that places a region in them.
//!
//! [`dma_region`](super) gives the path from the call to the allocator of
//! each device. The allocator's method table is the class 0x35C760: its
//! entry at +16 is the descriptor 0x32DA38 and its entry at +24 the
//! descriptor 0x32DAB0 [OFW-4.93 lv1 a:0x35C770-0x35C77F]
//! [OFW-4.93 lv1 a:0x32DA38-0x32DA3C] [OFW-4.93 lv1 a:0x32DAB0-0x32DAB4].
//!
//! # The blocks and their entries
//!
//! The allocator keeps a list of blocks at +24. A block keeps these words:
//! - the key of its owner at +8, the previous block at +24 and the next
//!   block at +32;
//! - its start at +40 and its size at +48;
//! - its page shift at +56 and its page size at +88;
//! - the head of its entry list at +64.
//!
//! Each region of the block is a 64-byte entry
//! [OFW-4.93 lv1 a:0x22AEC4-0x22AF04]. The entry keeps the key at +8, its
//! offset in the block at +16 and +40, its size at +48 and its block at
//! +56. The search inserts a new entry before the first entry with a
//! larger offset, so the list is in offset order
//! [OFW-4.93 lv1 a:0x22AF08-0x22AF48] [OFW-4.93 lv1 a:0x22B008-0x22B02C].
//!
//! # The search
//!
//! The search [OFW-4.93 lv1 a:0x22AC9C] gets the key, the size that
//! [`dma_region_rounded_size`](super::dma_region::dma_region_rounded_size) gives and the page shift
//! [OFW-4.93 lv1 a:0x22CFDC-0x22CFF0]. The alignment is the larger of the
//! size and the block's page size [OFW-4.93 lv1 a:0x22AD60-0x22AD70]. It
//! walks the blocks in list order. It skips a block whose key or page
//! shift differs [OFW-4.93 lv1 a:0x22AD1C-0x22AD50]. In each other block
//! it does these steps:
//! 1. When the block holds no entry, the region fits at the block's start
//!    if the block's size holds it [OFW-4.93 lv1 a:0x22AFDC-0x22AFF0].
//! 2. The first candidate is the end of the head entry, aligned up. lv1
//!    aligns the address, the block's start plus the offset, and not the
//!    offset. A candidate past the block's size ends the block
//!    [OFW-4.93 lv1 a:0x22AD74-0x22ADC0]. So the search never tries the
//!    gap before the head entry.
//! 3. For each later entry, the region fits at the candidate when the
//!    entry starts at or after the candidate and the gap holds the size.
//!    Otherwise the next candidate is the entry's end, aligned up, and a
//!    candidate past the block's size ends the block
//!    [OFW-4.93 lv1 a:0x22ADC4-0x22AE34].
//! 4. After the last entry, the region fits at the candidate when the
//!    rest of the block holds the size [OFW-4.93 lv1 a:0x22AFF4-0x22B004].
//!
//! The first fit is the answer [OFW-4.93 lv1 a:0x22AE58-0x22AE60].
//!
//! # A new block
//!
//! When no block fits, the search asks the allocator's method at +24 for
//! a new range [OFW-4.93 lv1 a:0x22B0B8-0x22B0E8]. That method
//! [OFW-4.93 lv1 a:0x22A6AC] gets a segment count and a stride from the
//! method at +16 [OFW-4.93 lv1 a:0x22A720-0x22A738]. It claims that many
//! segments of the allocator's first range, which `dma_region` describes.
//!
//! The method at +16 [OFW-4.93 lv1 a:0x22A424] gives the count and the
//! stride; see [`dma_block_size`] for one segment. A size above
//! [`DMA_BLOCK_SIZE_MAX`] - 1 gets one segment of 256 MB for each started
//! 256 MB [OFW-4.93 lv1 a:0x22A42C-0x22A45C].
//!
//! The search makes a 96-byte block of the range: its start, the count at
//! +72, the stride at +80, the size count x stride and the page size of
//! the shift [OFW-4.93 lv1 a:0x22B0F4-0x22B188]. It adds the block at the
//! tail of the list, because the compare method of the block class
//! returns 0 [OFW-4.93 lv1 a:0x22B184-0x22B1FC]
//! [OFW-4.93 lv1 a:0x22B268-0x22B278] [OFW-4.93 lv1 a:0x35C748-0x35C74C]
//! [OFW-4.93 lv1 a:0x32D8D0-0x32D8D4] [OFW-4.93 lv1 a:0x22A124-0x22A128].
//! Then it places the region at the block's start
//! [OFW-4.93 lv1 a:0x22B200-0x22B204] [OFW-4.93 lv1 a:0x22B25C-0x22B264].
//!
//! # The bus address
//!
//! The pool function subtracts the pool's words at +168 and +176 from the
//! found address, and adds [`DMA_BUS_OFFSET`]
//! [OFW-4.93 lv1 a:0x22D584-0x22D598] [OFW-4.93 lv1 a:0x22D6B8-0x22D6F0].
//! [`DMA_ALLOCATORS`] holds the sum of the two words for each device.
//!
//! # The capture
//!
//! The capture [`DMA_ENTRIES_CAPTURE`] reads each entry of each block of
//! the three allocators after boot. Each block's entries are the regions
//! of [`GAME_OS_DMA_REGIONS`] that lie in the block, at their offsets and
//! with their sizes, in offset order. No entry of lv1 is in a block.
//!
//! [`GAME_OS_DMA_REGIONS`]: super::GAME_OS_DMA_REGIONS

/// The address allocator of the partition's DMA regions of one device.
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
/// `None` if the size is above [`DMA_BLOCK_SIZE_MAX`]. lv1 then gives one
/// 256 MB segment for each started 256 MB, so the block takes more than
/// one segment [OFW-4.93 lv1 a:0x22A42C-0x22A45C]. lv1 takes that path
/// for a size of exactly [`DMA_BLOCK_SIZE_MAX`] too, so that size gets one
/// whole segment and is never multiplied by `scale`.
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
