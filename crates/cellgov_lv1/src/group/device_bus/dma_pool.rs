//! The address that lv1's DMA allocator gives a device's region in these
//! states:
//! - after a free;
//! - after a first region that no console capture gives;
//! - while the partition holds no region of the device.
//!
//! After a first region of the empty-pool answer and no free, a region of
//! the partition made each block, so the search runs on the same rebuilt
//! blocks as after a free.
//!
//! A close of the device and `free_device_dma_region` reach the same free
//! method. lv1's free calls the device's method at +112 with the region's
//! address [OFW-4.93 lv1 a:0x2276C8-0x2276E4]. That method reaches the
//! pool's release [OFW-4.93 lv1 a:0x22D918-0x22D924]
//! [OFW-4.93 lv1 a:0x22CEE0-0x22CEE4]. The release passes the address to
//! the free function of the allocator that the pool's word at +160
//! selects [OFW-4.93 lv1 a:0x22CA78-0x22CB08]. That function removes the
//! region's entry from its block [OFW-4.93 lv1 a:0x22AB28-0x22AB70]:
//! - A block that keeps another entry stays in the allocator, with a gap
//!   where the entry was. The next search tries that gap
//!   [OFW-4.93 lv1 a:0x22ADC4-0x22AE34], unless the entry was the
//!   block's head. The search starts at the end of the head entry
//!   [OFW-4.93 lv1 a:0x22AD74-0x22ADC0].
//! - An emptied block leaves the allocator and gives back its segment
//!   [OFW-4.93 lv1 a:0x22AC18-0x22AC3C] [OFW-4.93 lv1 a:0x2D8AA8-0x2D8AB4].
//!   The free's two checks fail only after lv1 destroys the owner of the
//!   partition's blocks [OFW-4.93 lv1 a:0x2D7658-0x2D7680]
//!   [OFW-4.93 lv1 a:0x2CBF6C-0x2CC0FC] [OFW-4.93 lv1 a:0x3049C8].
//!
//! So lv1's blocks of the device are the blocks that hold the partition's
//! regions, and each block's entries are those regions. The model
//! rebuilds those blocks from the partition's regions and runs lv1's
//! search on them; see [`cellgov_ps3_abi::lv1::device_bus`]. A new block
//! takes the first free segment of the device's own range in ascending
//! order [OFW-4.93 lv1 a:0x2D9634-0x2D96A8].
//!
//! The answer holds for the device of the freed region alone. lv1's init
//! gives the pool's word at +160 the value 2 for device 0, 8 for device 1
//! and 9 for device 2 [OFW-4.93 lv1 a:0x3A9924-0x3A9938]
//! [OFW-4.93 lv1 a:0x3A9A4C-0x3A9A5C] [OFW-4.93 lv1 a:0x3A9AA0-0x3A9AB0].
//! Each value selects an allocator with ranges of its own
//! [OFW-4.93 lv1 a:0x22CD58-0x22CD90] [OFW-4.93 lv1 a:0x22A1F0-0x22A214],
//! and the ranges of two devices do not overlap. A free gives back only
//! the segment of the freed address [OFW-4.93 lv1 a:0x2D8974-0x2D8990].
//!
//! The model makes these assumptions:
//! - No other caller claims a segment of the device's range. The I/O
//!   segments of `allocate_io_segment` stay at or below segment 7.
//! - lv1 holds no entry in the partition's blocks. The console capture of
//!   the block entries shows that after boot.
//! - Each block takes one segment. The model answers no region of more
//!   than a segment, which would make a larger block.

use cellgov_ps3_abi::lv1::device_bus::{
    dma_block_size, dma_page_size, dma_region_rounded_size, DmaAllocator, DMA_BLOCK_SIZE_MAX,
    DMA_SEGMENT_SHIFT,
};

use super::DmaRegion;
use crate::answer::UnmodelledError;

/// A call whose answer depends on a block size or a block order that the
/// partition's regions do not give.
pub(crate) const FREED_POOL: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region whose address comes from lv1's search of the partition's \
     blocks of the device and depends on the size of a block whose first region is freed, or \
     on the order of two blocks that both fit",
);

/// A call of more than a segment that the search answers.
pub(crate) const FREED_POOL_LARGE: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region of more than 256 MB whose address comes from lv1's search of \
     the partition's blocks of the device, whose block of more than one I/O segment is not \
     modelled",
);

/// A call that needs a new block when each segment of the range holds a
/// block.
pub(crate) const FREED_POOL_FULL: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region that needs a new block in lv1's search of the partition's \
     blocks of the device, while each I/O segment of the device's range holds a block, whose \
     failure answer is not read",
);

/// A call whose rounded size is 0 that the search answers.
pub(crate) const FREED_POOL_ZERO: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region whose size lv1 rounds to 0 at 64 bits and whose address \
     comes from lv1's search of the partition's blocks of the device, whose search for a \
     region of size 0 is not read",
);

/// A call of more than a segment while the partition holds no region of
/// the device.
pub(crate) const EMPTY_POOL_LARGE: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region of more than 256 MB for a device while the partition holds \
     no region of the device, whose block of more than one I/O segment is not modelled",
);

/// A call whose rounded size is 0 while the partition holds no region of
/// the device.
pub(crate) const EMPTY_POOL_ZERO: UnmodelledError = UnmodelledError::new(
    "an allocate_device_dma_region whose size lv1 rounds to 0 at 64 bits, for a device while \
     the partition holds no region of the device, whose search for a region of size 0 is not \
     read",
);

/// One block of the allocator, rebuilt from the partition's regions.
struct Block {
    /// The block's start, the first address of its segment.
    start: u64,
    page_shift: u64,
    /// The offset and the rounded size of each entry, in offset order.
    entries: Vec<(u64, u64)>,
}

impl Block {
    /// The block's size, when its region at offset 0 holds.
    ///
    /// lv1 places a region at offset 0 only when it makes the block, and
    /// the search never tries the gap before the head entry. So the
    /// region at offset 0 made the block.
    fn size(&self, scale: u64) -> Option<u64> {
        match self.entries.first() {
            Some(&(0, size)) => dma_block_size(size, self.page_shift, scale),
            _ => None,
        }
    }
}

/// Whether a block of size `size`, whose entries end at `end`, holds
/// `needed` bytes. `None` when no known size settles it.
fn holds(size: Option<u64>, end: u64, needed: u64) -> Option<bool> {
    match size {
        Some(size) => Some(size >= needed),
        None if needed <= end => Some(true),
        None => None,
    }
}

/// `value` aligned up to the power of two `align`.
fn align_up(value: u64, align: u64) -> u64 {
    (value + align - 1) & !(align - 1)
}

/// The offset in `block` at which lv1's search places a region of the
/// rounded size `size` with the alignment `align`.
///
/// `Ok(None)` when the region does not fit, and `Err` when the fit
/// depends on a size that no region of the block gives.
fn fit(block: &Block, size: u64, align: u64, scale: u64) -> Result<Option<u64>, UnmodelledError> {
    let block_size = block.size(scale);
    let end = block
        .entries
        .last()
        .map_or(0, |&(offset, length)| offset + length);
    let mut entries = block.entries.iter();
    // A rebuilt block holds a region, so its head entry exists.
    let Some(&(offset, length)) = entries.next() else {
        return Err(FREED_POOL);
    };
    let mut candidate = align_up(offset + length, align);
    if !holds(block_size, end, candidate).ok_or(FREED_POOL)? {
        return Ok(None);
    }
    for &(offset, length) in entries {
        if offset >= candidate && offset - candidate >= size {
            return Ok(Some(candidate));
        }
        candidate = align_up(offset + length, align);
        if !holds(block_size, end, candidate).ok_or(FREED_POOL)? {
            return Ok(None);
        }
    }
    let fits = holds(block_size, end, candidate + size).ok_or(FREED_POOL)?;
    Ok(fits.then_some(candidate))
}

/// The blocks that hold `held`, in segment order.
///
/// Every region of `held` lies in `allocator`'s first range.
fn blocks(allocator: &DmaAllocator, held: &[DmaRegion]) -> Result<Vec<Block>, UnmodelledError> {
    let mut blocks: Vec<Block> = Vec::new();
    for region in held {
        let found = allocator.found_address(region.address);
        let start = found & !(DMA_BLOCK_SIZE_MAX - 1);
        if !allocator.segments().contains(&(start >> DMA_SEGMENT_SHIFT)) {
            return Err(FREED_POOL);
        }
        let entry = (found - start, dma_region_rounded_size(region.size));
        match blocks.iter_mut().find(|block| block.start == start) {
            Some(block) if block.page_shift == region.page_shift => block.entries.push(entry),
            Some(_) => return Err(FREED_POOL),
            None => blocks.push(Block {
                start,
                page_shift: region.page_shift,
                entries: vec![entry],
            }),
        }
    }
    for block in &mut blocks {
        block.entries.sort_unstable();
    }
    blocks.sort_unstable_by_key(|block| block.start);
    Ok(blocks)
}

/// The bus address that lv1 gives a region of `size` bytes with pages of
/// 2^`page_shift` bytes, while the partition holds the regions `held` of
/// the device of `allocator`.
///
/// # Errors
///
/// - `FREED_POOL_ZERO` if the rounded size is 0.
/// - `FREED_POOL_LARGE` if the rounded size is more than a segment.
/// - `FREED_POOL` if the answer depends on a block size or a block order
///   that `held` does not give.
/// - `FREED_POOL_FULL` if the region needs a new block and each segment
///   of the range holds a block.
pub(crate) fn refill_address(
    allocator: &DmaAllocator,
    held: &[DmaRegion],
    size: u64,
    page_shift: u64,
) -> Result<u64, UnmodelledError> {
    let rounded = dma_region_rounded_size(size);
    if rounded == 0 {
        return Err(FREED_POOL_ZERO);
    }
    if dma_block_size(rounded, page_shift, allocator.block_scale).is_none() {
        return Err(FREED_POOL_LARGE);
    }
    let blocks = blocks(allocator, held)?;
    let align = rounded.max(dma_page_size(page_shift));
    let mut fits = Vec::new();
    for block in blocks.iter().filter(|block| block.page_shift == page_shift) {
        if let Some(offset) = fit(block, rounded, align, allocator.block_scale)? {
            fits.push(block.start + offset);
        }
    }
    match fits[..] {
        [found] => return Ok(allocator.bus_address(found)),
        [] => {}
        _ => return Err(FREED_POOL),
    }
    let segment = allocator
        .segments()
        .find(|&segment| {
            !blocks
                .iter()
                .any(|block| block.start >> DMA_SEGMENT_SHIFT == segment)
        })
        .ok_or(FREED_POOL_FULL)?;
    Ok(allocator.bus_address(segment << DMA_SEGMENT_SHIFT))
}

/// The bus address that lv1 gives a region of `size` bytes with pages of
/// 2^`page_shift` bytes, while the partition holds no region of the
/// device of `allocator`.
///
/// The allocator then holds no block of the partition:
/// - lv1 makes the partition's allocator on its first call, with an empty
///   block list [OFW-4.93 lv1 a:0x22CCA8-0x22CCB0]
///   [OFW-4.93 lv1 a:0x22CD88-0x22CD90] [OFW-4.93 lv1 a:0x22A204].
/// - A free or a close of the last region empties each block, and lv1
///   gives back its segment; see the module documentation.
///
/// So the search makes a new block of the first free segment of the
/// range. The console capture of lv1's segment bitmap after boot holds a
/// segment of each range only where a block of the partition lies. So
/// the new block takes the range's first segment, whatever the size.
///
/// # Errors
///
/// - `EMPTY_POOL_ZERO` if the rounded size is 0.
/// - `EMPTY_POOL_LARGE` if the rounded size is more than a segment.
pub(crate) fn empty_pool_address(
    allocator: &DmaAllocator,
    size: u64,
    page_shift: u64,
) -> Result<u64, UnmodelledError> {
    let rounded = dma_region_rounded_size(size);
    if rounded == 0 {
        return Err(EMPTY_POOL_ZERO);
    }
    if dma_block_size(rounded, page_shift, allocator.block_scale).is_none() {
        return Err(EMPTY_POOL_LARGE);
    }
    Ok(allocator.bus_address(allocator.segments().start << DMA_SEGMENT_SHIFT))
}

#[cfg(test)]
#[path = "tests/dma_pool_tests.rs"]
mod tests;
