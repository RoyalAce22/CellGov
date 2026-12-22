//! Hypercall 116, `allocate_io_segment`: lv1 gives the partition an I/O
//! segment of an I/O address space, for device DMA through the IOMMU.
//!
//! See [`cellgov_ps3_abi::lv1::device_bus`] for lv1's path. The state
//! holds each segment that the partition allocated.

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::ALLOCATE_IO_SEGMENT;
use cellgov_ps3_abi::lv1::device_bus::{
    io_segment_address, io_segment_check_r3, io_segment_worker, IO_SEGMENT_INDEX_MAX,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_BUSY, LV1_SUCCESS};

use super::{DeviceBusChange, DeviceBusState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: ALLOCATE_IO_SEGMENT,
    name: "allocate_io_segment",
    cost: None,
    handler: |request, input| allocate_segment(request, input.firmware, input.groups.device_bus()),
}];

/// One I/O segment that lv1 gave the partition in I/O address space 0.
///
/// lv1 keeps the owner partition, the segment, the size and the page
/// shift in its segment object [OFW-4.93 lv1 a:0x2D98C0-0x2D98F4]
/// [OFW-4.93 lv1 a:0x2D9974]. CellGov's hypervisor runs one partition,
/// and lv1 has one address space, so the state keeps neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct IoSegment {
    /// The segment's index. Its bus address is the index shifted left
    /// by 28.
    pub index: u64,
    /// The size in bytes, from r4.
    pub size: u64,
    /// The page shift, from r5.
    pub page_shift: u64,
}

impl IoSegment {
    /// The bus address that the answer gave in r4.
    pub const fn bus_address(&self) -> u64 {
        io_segment_address(self.index)
    }
}

/// Fields 1 to 3: the index, the size and the page shift.
impl LaneValue for IoSegment {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.index);
        lanes.lane(2, 0, self.size);
        lanes.lane(3, 0, self.page_shift);
    }
}

/// The call at a firmware whose worker no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("an allocate_io_segment at a firmware whose lv1 worker is not read");

/// A call whose size holds no whole page.
const NO_PAGE: UnmodelledError = UnmodelledError::new(
    "an allocate_io_segment whose size holds no whole page, whose page table lv1 sizes from the \
     page count 0",
);

/// Hypercall 116: allocates an I/O segment of r4 bytes with pages of
/// 2^r5 bytes in I/O address space r3.
///
/// A call that fails one of lv1's checks gets lv1's own r3 and r4 to r10
/// cleared. A call that passes them gets 0 in r3, the bus address in r4
/// and r5 to r10 cleared, and the answer carries the segment. lv1 writes
/// r4 only for a segment it gives, and leaves data from its own stack in
/// the other registers of r4 to r10. CellGov does not model that data.
///
/// lv1 gives the first free segment. The model makes these assumptions:
/// - lv1 holds no segment up to 7 for itself, as the capture after boot
///   shows.
/// - lv1's allocations of the segment object and its page table succeed.
///
/// When the partition holds segments 0 to 7, the call gets `LV1_BUSY`,
/// zero-extended, before lv1 sizes the page table
/// [OFW-4.93 lv1 a:0x2D954C-0x2D9550] [OFW-4.93 lv1 a:0x2D960C-0x2D9610]
/// [OFW-4.93 lv1 a:0x2D9974-0x2D9980] [OFW-4.93 lv1 a:0x2DA198-0x2DA1A4].
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the worker for `firmware`;
/// - the size is below one page.
///
/// Facts: `docs/reference/facts/lv1/device_bus.md`, sections `allocate_io_segment`, `The I/O segment function` and `The kernel's I/O segment call`.
pub(crate) fn allocate_segment(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &DeviceBusState,
) -> HypercallDisposition {
    if firmware.is_none_or(|fw| io_segment_worker(fw).is_none()) {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let (space, size, page_shift) = (request.r(3), request.r(4), request.r(5));
    if let Some(r3) = io_segment_check_r3(space, size, page_shift) {
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []));
    }
    let Some(index) = (0..=IO_SEGMENT_INDEX_MAX).find(|&n| !state.holds_io_segment(n)) else {
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
            zero_extended(LV1_BUSY),
            [],
        ));
    };
    if size >> page_shift == 0 {
        return NO_PAGE.refusal(request);
    }
    let segment = IoSegment {
        index,
        size,
        page_shift,
    };
    let mut answer =
        HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [segment.bus_address()]);
    answer.push_change(DeviceBusChange::IoSegmentAllocated(segment));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/io_segment_tests.rs"]
mod tests;
