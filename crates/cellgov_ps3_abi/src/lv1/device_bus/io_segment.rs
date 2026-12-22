//! The facts of `allocate_io_segment` and `release_io_segment`: the
//! workers, their checks, and the I/O segment that lv1 gives the
//! partition.
//!
//! An allocation writes the slot of r4 only when it returns 0. So r5 to
//! r10, and r4 after a failed allocation, hold data that lv1 does not set.
//! A release writes no slot of r4 to r10.
//!
//! Facts: `docs/reference/facts/lv1/device_bus.md`, sections
//! `allocate_io_segment`, `The I/O segment function`,
//! `The kernel's I/O segment call`, `release_io_segment` and
//! `The I/O segment release function`.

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
/// The check takes 12 and 24 at once, and 16 and 20 only when two TOC
/// slots differ. On 4.93 the two slots always differ.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The I/O page shift check`.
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
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The I/O segment function`.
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
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, section
/// `The I/O segment release function`.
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
