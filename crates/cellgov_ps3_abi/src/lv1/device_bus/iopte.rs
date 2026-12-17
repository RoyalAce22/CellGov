//! The facts of `put_iopte`: the worker, its checks, and the kernel's
//! calls.
//!
//! # The path
//!
//! Hypercall 15 reaches lv1's memory call thunk [OFW-4.93 lv1 a:0x2C89CC].
//! Its descriptor [OFW-4.93 lv1 a:0x346C20] names the worker
//! [OFW-4.93 lv1 a:0x2D8328]. The worker gives the caller's r3 to r7 and
//! the I/O id check flag 1 to the IOPTE write function
//! [OFW-4.93 lv1 a:0x2D833C-0x2D8354]. It stores the function's r3 as
//! the caller's r3 [OFW-4.93 lv1 a:0x2D835C].
//!
//! # The checks
//!
//! The write function does these steps. The first failure is the
//! answer:
//! 1. It refuses an address space at or above the count with
//!    [`IO_SEGMENT_NO_SPACE_R3`] [OFW-4.93 lv1 a:0x2D7E9C-0x2D7EE8]
//!    [OFW-4.93 lv1 a:0x2D82C8-0x2D82D8].
//! 2. It refuses a bus address at or above 2 to the power of
//!    [`IO_ADDRESS_SPACE_SHIFT`] with [`PUT_IOPTE_ADDRESS_R3`]
//!    [OFW-4.93 lv1 a:0x2D7EEC-0x2D7F0C] [OFW-4.93 lv1 a:0x2D827C-0x2D828C].
//! 3. It refuses an I/O id above [`PUT_IOPTE_IO_ID_MAX`] with
//!    [`PUT_IOPTE_IO_ID_R3`] [OFW-4.93 lv1 a:0x2D7F10-0x2D7F14]
//!    [OFW-4.93 lv1 a:0x2D82DC-0x2D82EC].
//! 4. It refuses flags that set a bit outside [`PUT_IOPTE_FLAGS_MASK`]
//!    with [`PUT_IOPTE_FLAGS_R3`] [OFW-4.93 lv1 a:0x2D7F18-0x2D7F34].
//! 5. It checks the I/O id against lv1's table of I/O ids and the
//!    calling partition [OFW-4.93 lv1 a:0x2D7F68-0x2D8068]. The id
//!    [`PUT_IOPTE_FREE_IO_ID`] passes at once
//!    [OFW-4.93 lv1 a:0x2D8058-0x2D805C]. The id 0 also passes when a
//!    lv1 global word is not 0 [OFW-4.93 lv1 a:0x2D8040-0x2D8054], and
//!    each id passes for a partition whose byte at +152 is not 0
//!    [OFW-4.93 lv1 a:0x2D8060-0x2D8068]. Another id that the partition
//!    does not own gets `LV1_ACCESS_VIOLATION` (-5), with r6 marked
//!    [OFW-4.93 lv1 a:0x2D806C-0x2D80A8].
//! 6. Bits 28 and up of the bus address select a segment
//!    [OFW-4.93 lv1 a:0x2D80C4]. It refuses a segment with no object, or
//!    with an owner other than the calling partition, with
//!    [`PUT_IOPTE_NO_ENTRY_R3`] [OFW-4.93 lv1 a:0x2D80C0-0x2D8198]
//!    [OFW-4.93 lv1 a:0x2D822C-0x2D8254].
//! 7. It calls the segment's write function [OFW-4.93 lv1 a:0x2D6248]
//!    with the offset of the bus address in the segment
//!    [OFW-4.93 lv1 a:0x2D819C-0x2D81AC].
//!
//! The write function turns a nonzero answer of the segment's write
//! function into r3 [OFW-4.93 lv1 a:0x2D81B0-0x2D8228]:
//! - an address failure gives [`PUT_IOPTE_ADDRESS_R3`]
//!   [OFW-4.93 lv1 a:0x2D827C-0x2D828C] [OFW-4.93 lv1 a:0x2D82A4-0x2D82B4];
//! - a region failure gives [`PUT_IOPTE_NO_ENTRY_R3`]
//!   [OFW-4.93 lv1 a:0x2D8210-0x2D822C];
//! - two other region answers give `LV1_ALIGNMENT_ERROR` (-23) with no
//!   register marked [OFW-4.93 lv1 a:0x2D82F0-0x2D82FC], and
//!   `LV1_ACCESS_VIOLATION` (-5) with r4 marked
//!   [OFW-4.93 lv1 a:0x2D8300-0x2D8310];
//! - each other value gives `LV1_INTERNAL_ERROR` (-32768) with no
//!   register marked [OFW-4.93 lv1 a:0x2D82B8-0x2D82C4].
//!
//! The segment's write function does these steps:
//! 1. It refuses a logical partition address that is not aligned to the
//!    segment's page [OFW-4.93 lv1 a:0x2D62A0-0x2D62B4]
//!    [OFW-4.93 lv1 a:0x2D65D4-0x2D65E8]. It refuses an offset at or
//!    above the segment's size [OFW-4.93 lv1 a:0x2D62B8-0x2D62C4]. The
//!    write function gives [`PUT_IOPTE_ADDRESS_R3`] for both
//!    [OFW-4.93 lv1 a:0x2D81B0-0x2D81CC] [OFW-4.93 lv1 a:0x2D82A4-0x2D82B4].
//! 2. When the flags set a bit of [`IOPTE_PP_MASK`], it finds the region
//!    of the partition that holds the logical partition address
//!    [OFW-4.93 lv1 a:0x2D62C8-0x2D62D4] [OFW-4.93 lv1 a:0x2D6564-0x2D6580].
//!    An address that no region holds gets [`PUT_IOPTE_NO_ENTRY_R3`]
//!    [OFW-4.93 lv1 a:0x2D5964-0x2D5974] [OFW-4.93 lv1 a:0x2D5A58-0x2D5A70]
//!    [OFW-4.93 lv1 a:0x2D8210-0x2D822C].
//! 3. Under the segment's lock, it refuses a segment that is in release
//!    with the value 7 [OFW-4.93 lv1 a:0x2D6310-0x2D631C]. The write
//!    function gives that value as `LV1_INTERNAL_ERROR`.
//! 4. When the flags set a bit of [`IOPTE_PP_MASK`], the region's method
//!    gives the real address of the page
//!    [OFW-4.93 lv1 a:0x2D636C-0x2D63CC]. A nonzero answer of the method
//!    is the function's answer [OFW-4.93 lv1 a:0x2D6584-0x2D6594].
//! 5. It clears the page's old entry, if any, and invalidates the
//!    IOMMU's copy of it [OFW-4.93 lv1 a:0x2D63DC-0x2D6428].
//! 6. When the flags set a bit of [`IOPTE_PP_MASK`], it writes the entry:
//!    the flags, the real address and the I/O id
//!    [OFW-4.93 lv1 a:0x2D6478-0x2D6498]. Otherwise the page keeps no
//!    entry [OFW-4.93 lv1 a:0x2D6474] [OFW-4.93 lv1 a:0x2D65EC-0x2D65F0].
//!    Then it returns 0 [OFW-4.93 lv1 a:0x2D64F4].
//!
//! The write function writes no slot of r4 to r10, so they hold data
//! that lv1 does not set.
//!
//! # The kernel's calls
//!
//! The 4.93 kernel's audio driver maps the title's shared memory into
//! its I/O segment:
//! - The open keeps the segment's bus address and the I/O id 1 in the
//!   driver's object [OFW-4.93 lv2_kernel a:0x800000000011A144-0x800000000011A15C].
//! - The import gives them to the kernel's IOPTE function with the flags
//!   word 0 [OFW-4.93 lv2_kernel a:0x8000000000119DFC]
//!   [OFW-4.93 lv2_kernel a:0x8000000000119E18-0x8000000000119E20].
//! - That function turns the flags word 0 into [`KERNEL_IOPTE_FLAGS`]
//!   [OFW-4.93 lv2_kernel a:0x800000000007D1D0-0x800000000007D274].
//! - For each page, it sends the call with address space 0, the page's
//!   bus address, the page's logical partition address, the I/O id and
//!   the flags [OFW-4.93 lv2_kernel a:0x800000000007D380-0x800000000007D3C4].
//!
//! The capture [`IO_SEGMENT_CAPTURE`] shows the entries of segment 0 on
//! the reference console after boot. Each of its 32 pages holds an entry
//! with [`KERNEL_IOPTE_FLAGS`] and the I/O id 1.
//!
//! [`IO_SEGMENT_CAPTURE`]: super::IO_SEGMENT_CAPTURE

use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

use super::{
    IoSegmentWorker, IO_ADDRESS_SPACE_COUNT, IO_ADDRESS_SPACE_SHIFT, IO_SEGMENT_NO_SPACE_R3,
};

/// Each firmware whose lv1 image shows the worker of hypercall 15,
/// ascending.
///
/// The descriptor is the entry of hypercall 15 in the live 4.93 memory
/// call table ([`crate::lv1::table::LIVE_TABLE_CAPTURE`]).
pub const PUT_IOPTE_WORKERS: &[IoSegmentWorker] = &[IoSegmentWorker {
    firmware: "4.93",
    descriptor: 0x346C20,
    worker: 0x2D8328,
}];

/// The worker of hypercall 15 in the firmware version `firmware`, or
/// `None` when no lv1 image read shows it.
pub fn put_iopte_worker(firmware: &str) -> Option<&'static IoSegmentWorker> {
    PUT_IOPTE_WORKERS
        .iter()
        .find(|worker| worker.firmware == firmware)
}

/// The largest I/O id that lv1 takes [OFW-4.93 lv1 a:0x2D7F10].
pub const PUT_IOPTE_IO_ID_MAX: u64 = 0x7FF;

/// The IOPTE flags that lv1 takes: bits 0 to 4 and bit 52, in the bit
/// order in which bit 0 is the most significant
/// [OFW-4.93 lv1 a:0x2D7F18-0x2D7F20].
pub const PUT_IOPTE_FLAGS_MASK: u64 = 0xF800_0000_0000_0800;

/// The page protection bits of the IOPTE flags, bits 0 and 1
/// [OFW-4.93 lv1 a:0x2D62C8]. A call that sets neither bit clears the
/// page's entry.
pub const IOPTE_PP_MASK: u64 = 0xC000_0000_0000_0000;

/// The I/O id that passes lv1's I/O id check for every partition
/// [OFW-4.93 lv1 a:0x2D8058-0x2D805C].
pub const PUT_IOPTE_FREE_IO_ID: u64 = 1;

/// The flags of each call of the 4.93 kernel: both page protection bits
/// and bit 2 [OFW-4.93 lv2_kernel a:0x800000000007D1D0-0x800000000007D274].
pub const KERNEL_IOPTE_FLAGS: u64 = 0xE000_0000_0000_0000;

/// The r3 of a bus address that is out of range or past the segment's
/// size, or of a logical partition address not aligned to a page:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r4 marked
/// [OFW-4.93 lv1 a:0x2D827C-0x2D828C].
///
/// Bit 32 marks r3, bit 33 r4, bit 34 r5, bit 35 r6 and bit 36 r7.
pub const PUT_IOPTE_ADDRESS_R3: u64 = (1 << 33) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of an I/O id above [`PUT_IOPTE_IO_ID_MAX`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r6 marked
/// [OFW-4.93 lv1 a:0x2D82DC-0x2D82EC].
pub const PUT_IOPTE_IO_ID_R3: u64 = (1 << 35) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of flags that set a bit outside [`PUT_IOPTE_FLAGS_MASK`]:
/// `LV1_ILLEGAL_PARAMETER_VALUE` (-17), with r7 marked
/// [OFW-4.93 lv1 a:0x2D7F28-0x2D7F34].
pub const PUT_IOPTE_FLAGS_R3: u64 = (1 << 36) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE);

/// The r3 of a segment that the caller does not own, or of a logical
/// partition address that no region of the caller holds:
/// `LV1_NO_ENTRY` (-6), with r4 marked [OFW-4.93 lv1 a:0x2D822C-0x2D8254].
pub const PUT_IOPTE_NO_ENTRY_R3: u64 = (1 << 33) | zero_extended(LV1_NO_ENTRY);

/// The r3 of lv1's first failed check of a `put_iopte` that needs no
/// state, or `None` when each check passes.
///
/// The checks are the address space `space`, the range of the bus
/// address `address`, the I/O id `io_id`, then the flags `flags`. lv1
/// compares each value at 64 bits.
pub const fn put_iopte_check_r3(space: u64, address: u64, io_id: u64, flags: u64) -> Option<u64> {
    if space >= IO_ADDRESS_SPACE_COUNT {
        return Some(IO_SEGMENT_NO_SPACE_R3);
    }
    if address >= 1 << IO_ADDRESS_SPACE_SHIFT {
        return Some(PUT_IOPTE_ADDRESS_R3);
    }
    if io_id > PUT_IOPTE_IO_ID_MAX {
        return Some(PUT_IOPTE_IO_ID_R3);
    }
    if flags & !PUT_IOPTE_FLAGS_MASK != 0 {
        return Some(PUT_IOPTE_FLAGS_R3);
    }
    None
}

#[cfg(test)]
#[path = "tests/iopte_tests.rs"]
mod tests;
