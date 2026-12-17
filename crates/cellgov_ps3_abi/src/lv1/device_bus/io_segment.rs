//! The facts of `allocate_io_segment` and `release_io_segment`: the
//! workers, their checks, and the I/O segment that lv1 gives the
//! partition.
//!
//! # The path
//!
//! Hypercall 116 reaches lv1's memory call thunk [OFW-4.93 lv1 a:0x2C89CC].
//! The array at [OFW-4.93 lv1 a:0x362060-0x36206F] gives 116 the
//! descriptor [OFW-4.93 lv1 a:0x346D10], and the descriptor names the
//! worker [OFW-4.93 lv1 a:0x2DA1F0]. The thunk keeps the caller's r3 to
//! r10 in its frame [OFW-4.93 lv1 a:0x2C8A10-0x2C8A2C]. The worker passes
//! these values to the segment function [OFW-4.93 lv1 a:0x2D9D20]
//! [OFW-4.93 lv1 a:0x2DA20C-0x2DA234]:
//! - r3 as the I/O address space, r4 as the size and r5 as the page
//!   shift;
//! - the caller's partition;
//! - no fixed segment, so the function takes the first free segment;
//! - the frame's slot of r4 for the bus address.
//!
//! The worker stores the function's r3 as the caller's r3
//! [OFW-4.93 lv1 a:0x2DA23C].
//!
//! # The checks
//!
//! The segment function does these steps. The first failure is the
//! answer:
//! 1. It refuses an address space at or above the count of lv1's I/O
//!    address spaces with [`IO_SEGMENT_NO_SPACE_R3`]
//!    [OFW-4.93 lv1 a:0x2D9D38-0x2D9D98]. The count is the word at the
//!    address in the TOC slot r2 - 8480. [`IO_SEGMENT_CAPTURE`] reads 1.
//! 2. It refuses a size above [`IO_SEGMENT_SIZE_MAX`] with
//!    [`IO_SEGMENT_SIZE_R3`] [OFW-4.93 lv1 a:0x2D9E1C-0x2D9E70]. It also
//!    refuses a size that is not below 2 to the power of
//!    [`IO_ADDRESS_SPACE_SHIFT`]. That size is above
//!    [`IO_SEGMENT_SIZE_MAX`] too.
//! 3. It refuses a page shift that is not one of
//!    [`IO_SEGMENT_PAGE_SHIFTS`] with [`IO_SEGMENT_PAGE_SHIFT_R3`]
//!    [OFW-4.93 lv1 a:0x2D9E74-0x2D9E90] [OFW-4.93 lv1 a:0x2DA1D4-0x2DA1EC].
//! 4. It makes the segment object [OFW-4.93 lv1 a:0x2D9E98-0x2D9EE0]. The
//!    object takes the first free segment of the address space
//!    [OFW-4.93 lv1 a:0x2D953C-0x2D9550]. A segment above
//!    [`IO_SEGMENT_INDEX_MAX`] goes back to the free segments
//!    [OFW-4.93 lv1 a:0x2D960C-0x2D9610] [OFW-4.93 lv1 a:0x2D9780-0x2D9848],
//!    and the call gets `LV1_BUSY` (-9), zero-extended
//!    [OFW-4.93 lv1 a:0x2D9974-0x2D9980] [OFW-4.93 lv1 a:0x2D9EF0-0x2D9F08]
//!    [OFW-4.93 lv1 a:0x2DA198-0x2DA1A4].
//! 5. It writes the segment's entry in the address space's segment table
//!    [OFW-4.93 lv1 a:0x2D9FC0-0x2DA030]. Then it stores
//!    [`io_segment_address`] of the segment in the slot of r4 and returns 0
//!    [OFW-4.93 lv1 a:0x2DA0F8-0x2DA108].
//!
//! A failure to allocate the object or its page table gets
//! `LV1_RESOURCE_SHORTAGE` (-2) [OFW-4.93 lv1 a:0x2DA1C4-0x2DA1CC].
//!
//! The thunk copies r4 to r10 from its frame
//! [OFW-4.93 lv1 a:0x2C8B14-0x2C8B34]. The segment function writes the
//! slot of r4 only on the path that returns 0 [OFW-4.93 lv1 a:0x2DA0F8-0x2DA104],
//! so r5 to r10, and r4 after a failed call, hold data that lv1 does not set.
//!
//! # The kernel's call
//!
//! The 4.93 kernel's audio driver sends one call of address space 0,
//! 0x20000 bytes and pages of 4 KB:
//! - The driver passes the size and the flag of pages of 4 KB
//!   [OFW-4.93 lv2_kernel a:0x800000000011A108-0x800000000011A118].
//! - The flag selects page shift 12
//!   [OFW-4.93 lv2_kernel a:0x800000000007D188-0x800000000007D1A4].
//! - The call sets address space 0
//!   [OFW-4.93 lv2_kernel a:0x800000000007D13C-0x800000000007D148].
//!
//! The capture [`IO_SEGMENT_CAPTURE`] shows that call's segment on the
//! reference console after boot: segment 0, with the partition's owner,
//! that size and that page shift. The partition holds no other segment up
//! to [`IO_SEGMENT_INDEX_MAX`].
//!
//! # The release
//!
//! Hypercall 117 reaches the same thunk. Its descriptor
//! [OFW-4.93 lv1 a:0x346C80] names the worker [OFW-4.93 lv1 a:0x2D8FF4].
//! The worker passes r3 as the I/O address space and r4 as the bus
//! address to the release function [OFW-4.93 lv1 a:0x2D890C], with the
//! owner check on [OFW-4.93 lv1 a:0x2D9008-0x2D9018]. It stores the
//! function's r3 as the caller's r3 [OFW-4.93 lv1 a:0x2D9020].
//!
//! The release function does these steps. The first failure is the
//! answer:
//! 1. It refuses an address space at or above the count with
//!    [`IO_SEGMENT_NO_SPACE_R3`] [OFW-4.93 lv1 a:0x2D890C-0x2D894C]
//!    [OFW-4.93 lv1 a:0x2D8F38-0x2D8F48].
//! 2. It refuses a bus address at or above 2 to the power of
//!    [`IO_ADDRESS_SPACE_SHIFT`] with [`IO_SEGMENT_RELEASE_RANGE_R3`]
//!    [OFW-4.93 lv1 a:0x2D8950-0x2D8970] [OFW-4.93 lv1 a:0x2D8F4C-0x2D8F58].
//! 3. It refuses a bus address that is not the start of a segment with
//!    [`IO_SEGMENT_RELEASE_NO_ENTRY_R3`] [OFW-4.93 lv1 a:0x2D8974-0x2D897C]
//!    [OFW-4.93 lv1 a:0x2D8AB8-0x2D8AC4].
//! 4. It refuses a free segment with [`IO_SEGMENT_RELEASE_NO_ENTRY_R3`]
//!    [OFW-4.93 lv1 a:0x2D8980-0x2D899C]. A segment whose slot holds no
//!    object gets the same answer [OFW-4.93 lv1 a:0x2D8A40-0x2D8A48].
//! 5. It refuses a segment of another owner with `LV1_ACCESS_VIOLATION`
//!    (-5), with r4 marked [OFW-4.93 lv1 a:0x2D8A4C-0x2D8A9C]. lv1's own
//!    segments have the owner 0, so the check refuses them too.
//! 6. It refuses a segment that is already in release with
//!    [`IO_SEGMENT_RELEASE_NO_ENTRY_R3`] [OFW-4.93 lv1 a:0x2D8AA8-0x2D8AB4]
//!    [OFW-4.93 lv1 a:0x2D5DE4-0x2D5DF0].
//! 7. It removes the segment's I/O page table entries
//!    [OFW-4.93 lv1 a:0x2D5DF4-0x2D5F40] and clears the segment table
//!    entry [OFW-4.93 lv1 a:0x2D8B04-0x2D8B10]. It clears the segment's
//!    slot [OFW-4.93 lv1 a:0x2D8BBC-0x2D8C14].
//! 8. When it finds the partition's record in the address space
//!    [OFW-4.93 lv1 a:0x2D8C20-0x2D8C44], it marks the segment free
//!    [OFW-4.93 lv1 a:0x2D8C84-0x2D8D6C] [OFW-4.93 lv1 a:0x2CA544-0x2CA570].
//!    Then it returns 0 [OFW-4.93 lv1 a:0x2D8DC4]. When it does not find
//!    the record, it returns 0 and the segment stays held
//!    [OFW-4.93 lv1 a:0x2D8F60-0x2D8F64].
//!
//! The release function writes no slot of r4 to r10, so they hold data
//! that lv1 does not set.

use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// The worker of an I/O segment hypercall in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IoSegmentWorker {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The memory call descriptor of the hypercall.
    pub descriptor: u32,
    /// The address of the worker that the descriptor names.
    pub worker: u32,
}

/// Each firmware whose lv1 image shows the worker of hypercall 116,
/// ascending.
///
/// The descriptor is the entry of hypercall 116 in the live 4.93 memory
/// call table ([`crate::lv1::table::LIVE_TABLE_CAPTURE`]).
pub const IO_SEGMENT_WORKERS: &[IoSegmentWorker] = &[IoSegmentWorker {
    firmware: "4.93",
    descriptor: 0x346D10,
    worker: 0x2DA1F0,
}];

/// The worker of hypercall 116 in the firmware version `firmware`, or
/// `None` when no lv1 image read shows it.
pub fn io_segment_worker(firmware: &str) -> Option<&'static IoSegmentWorker> {
    IO_SEGMENT_WORKERS
        .iter()
        .find(|worker| worker.firmware == firmware)
}

/// Each firmware whose lv1 image shows the worker of hypercall 117,
/// ascending.
///
/// The descriptor is the entry of hypercall 117 in the live 4.93 memory
/// call table ([`crate::lv1::table::LIVE_TABLE_CAPTURE`]).
pub const IO_SEGMENT_RELEASE_WORKERS: &[IoSegmentWorker] = &[IoSegmentWorker {
    firmware: "4.93",
    descriptor: 0x346C80,
    worker: 0x2D8FF4,
}];

/// The worker of hypercall 117 in the firmware version `firmware`, or
/// `None` when no lv1 image read shows it.
pub fn io_segment_release_worker(firmware: &str) -> Option<&'static IoSegmentWorker> {
    IO_SEGMENT_RELEASE_WORKERS
        .iter()
        .find(|worker| worker.firmware == firmware)
}

/// The console capture of the I/O segment that lv1 holds for the
/// kernel's call, and of the segment table around it.
///
/// The value is the capture's ID in the microtest suite. Its README gives the
/// method and the analysis.
pub const IO_SEGMENT_CAPTURE: &str = "lv1_io_segment";

/// The count of lv1's I/O address spaces, as the reference console holds
/// it. Address space 0 is the only one.
pub const IO_ADDRESS_SPACE_COUNT: u64 = 1;

/// The base-2 logarithm of the size of an I/O segment.
///
/// The bus address of segment n is n shifted left by this value
/// [OFW-4.93 lv1 a:0x2DA0FC].
pub const IO_SEGMENT_SHIFT: u32 = 28;

/// The largest size of an I/O segment in bytes
/// [OFW-4.93 lv1 a:0x2D9E68-0x2D9E70].
pub const IO_SEGMENT_SIZE_MAX: u64 = 1 << IO_SEGMENT_SHIFT;

/// The page shifts that lv1 takes, ascending.
///
/// The check takes 12 and 24 at once. It takes 16 and 20 when the two
/// TOC slots that it compares differ [OFW-4.93 lv1 a:0x2B9DB0-0x2B9DFC].
/// The slots hold the addresses 0x3298B2, 0x3298B3 and 0x3298B1
/// [OFW-4.93 lv1 a:0x357230-0x357247], so they always differ.
pub const IO_SEGMENT_PAGE_SHIFTS: [u64; 4] = [12, 16, 20, 24];

/// The largest segment that the call gives
/// [OFW-4.93 lv1 a:0x2D960C-0x2D9610].
pub const IO_SEGMENT_INDEX_MAX: u64 = 7;

/// The r3 for an address space at or above [`IO_ADDRESS_SPACE_COUNT`]:
/// `LV1_NO_ENTRY` (-6), with r3 marked in the high word
/// [OFW-4.93 lv1 a:0x2D9D84-0x2D9D98].
///
/// Bit 32 marks r3, bit 33 r4 and bit 34 r5.
pub const IO_SEGMENT_NO_SPACE_R3: u64 = (1 << 32) | zero_extended(LV1_NO_ENTRY);

/// The r3 for a size above [`IO_SEGMENT_SIZE_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r4 marked
/// [OFW-4.93 lv1 a:0x2D9E40-0x2D9E54].
pub const IO_SEGMENT_SIZE_R3: u64 = (1 << 33) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 for a page shift that is not one of [`IO_SEGMENT_PAGE_SHIFTS`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r5 marked
/// [OFW-4.93 lv1 a:0x2DA1D4-0x2DA1E8].
pub const IO_SEGMENT_PAGE_SHIFT_R3: u64 = (1 << 34) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of lv1's first failed check of an `allocate_io_segment` in the
/// address space `space`, of `size` bytes and the page shift `page_shift`,
/// or `None` when each check passes.
///
/// lv1 compares each value at 64 bits.
pub const fn io_segment_check_r3(space: u64, size: u64, page_shift: u64) -> Option<u64> {
    if space >= IO_ADDRESS_SPACE_COUNT {
        return Some(IO_SEGMENT_NO_SPACE_R3);
    }
    if size > IO_SEGMENT_SIZE_MAX {
        return Some(IO_SEGMENT_SIZE_R3);
    }
    let shifts = IO_SEGMENT_PAGE_SHIFTS;
    if page_shift != shifts[0]
        && page_shift != shifts[1]
        && page_shift != shifts[2]
        && page_shift != shifts[3]
    {
        return Some(IO_SEGMENT_PAGE_SHIFT_R3);
    }
    None
}

/// The bus address of I/O segment `index`.
pub const fn io_segment_address(index: u64) -> u64 {
    index << IO_SEGMENT_SHIFT
}

/// The base-2 logarithm of the size of I/O address space 0.
///
/// lv1 reads it from the word at +16 of the address space
/// [OFW-4.93 lv1 a:0x2D8950-0x2D8968]. The capture `lv1_device_dma_segments`
/// reads 35 there.
pub const IO_ADDRESS_SPACE_SHIFT: u32 = 35;

/// The r3 of a release whose bus address is at or above 2 to the power
/// of [`IO_ADDRESS_SPACE_SHIFT`]: `LV1_ILLEGAL_PARAMETER_VALUE` (-17),
/// with r4 marked [OFW-4.93 lv1 a:0x2D8F4C-0x2D8F58].
pub const IO_SEGMENT_RELEASE_RANGE_R3: u64 = (1 << 33) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of a release of a bus address that starts no segment of the
/// caller: `LV1_NO_ENTRY` (-6), with r4 marked
/// [OFW-4.93 lv1 a:0x2D8AB8-0x2D8AC4].
pub const IO_SEGMENT_RELEASE_NO_ENTRY_R3: u64 = (1 << 33) | zero_extended(LV1_NO_ENTRY);

/// The r3 of lv1's first failed check of a `release_io_segment` of the
/// bus address `address` in the address space `space`, or `None` when
/// each check passes.
///
/// The checks need no state: the address space, the range of the
/// address, then the start of a segment. lv1 compares each value at 64
/// bits.
pub const fn io_segment_release_check_r3(space: u64, address: u64) -> Option<u64> {
    if space >= IO_ADDRESS_SPACE_COUNT {
        return Some(IO_SEGMENT_NO_SPACE_R3);
    }
    if address >= 1 << IO_ADDRESS_SPACE_SHIFT {
        return Some(IO_SEGMENT_RELEASE_RANGE_R3);
    }
    if address & (IO_SEGMENT_SIZE_MAX - 1) != 0 {
        return Some(IO_SEGMENT_RELEASE_NO_ENTRY_R3);
    }
    None
}

/// The I/O segment whose bus address is `address`.
pub const fn io_segment_index(address: u64) -> u64 {
    address >> IO_SEGMENT_SHIFT
}

#[cfg(test)]
#[path = "tests/io_segment_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/io_segment_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/io_segment_release_tests.rs"]
mod release_tests;
