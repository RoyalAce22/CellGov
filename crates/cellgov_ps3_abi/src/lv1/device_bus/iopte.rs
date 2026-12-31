//! The facts of `put_iopte`: the worker, its checks, and the kernel's
//! calls.
//!
//! lv1 writes no slot of r4 to r10, so they hold data that lv1 does not
//! set.
//!
//! Facts: `hcall:put_iopte`, `topic:lv1.device_bus.iopte_write_function`,
//! `topic:lv1.device_bus.iopte_segment_write_function`,
//! `topic:lv1.device_bus.kernel_s_iopte_calls`.

use crate::lv1::status::{
    zero_extended, LV1_ALIGNMENT_ERROR, LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY,
};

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

/// The page protection bit with which a device can read the page.
///
/// [CBE-Handbook p:170 s:7.3.4.2] PP = 01 or 11 permits a read of the page by the I/O unit.
pub const IOPTE_PP_READ: u64 = 0x4000_0000_0000_0000;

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

/// The r3 of an I/O page larger than the pages of the memory region that
/// holds the logical partition address: `LV1_ALIGNMENT_ERROR` (-23), with
/// no register marked [OFW-4.93 lv1 a:0x2D82F0-0x2D82FC].
pub const PUT_IOPTE_PAGE_SIZE_R3: u64 = zero_extended(LV1_ALIGNMENT_ERROR);

/// The r3 of lv1's first failed check of a `put_iopte` that needs no
/// state, or `None` when each check passes.
///
/// The checks are the address space `space`, the range of the bus
/// address `address`, the I/O id `io_id`, then the flags `flags`. lv1
/// compares each value at 64 bits.
///
/// Facts: `topic:lv1.device_bus.iopte_write_function`.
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
