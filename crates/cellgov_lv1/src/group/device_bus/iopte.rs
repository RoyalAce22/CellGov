//! Hypercall 15, `put_iopte`: lv1 writes or clears the I/O page table
//! entry of one page of an I/O segment that the partition holds.
//!
//! See [`cellgov_ps3_abi::lv1::device_bus`] for lv1's path. The state
//! holds each entry that lv1 wrote for the partition.

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::PUT_IOPTE;
use cellgov_ps3_abi::lv1::device_bus::{
    io_segment_index, put_iopte_check_r3, put_iopte_worker, IOPTE_PP_MASK, IO_SEGMENT_INDEX_MAX,
    IO_SEGMENT_SHIFT, PUT_IOPTE_ADDRESS_R3, PUT_IOPTE_FREE_IO_ID, PUT_IOPTE_NO_ENTRY_R3,
    PUT_IOPTE_PAGE_SIZE_R3,
};
use cellgov_ps3_abi::lv1::memory::ALLOCATE_MEMORY_PAGE_SIZE_EXP_MIN;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::dma_map::in_partition_memory;
use super::{DeviceBusChange, DeviceBusState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::memory::region::MemoryState;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: PUT_IOPTE,
    name: "put_iopte",
    cost: None,
    handler: |request, input| {
        put_iopte(
            request,
            input.firmware,
            input.groups.device_bus(),
            input.groups.memory().regions(),
        )
    },
}];

/// One page of an I/O segment of the partition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct IoPage {
    /// The segment's index.
    pub segment: u64,
    /// The page's index in the segment.
    pub page: u64,
}

/// One I/O page table entry that lv1 wrote for the partition.
///
/// lv1's entry holds the flags, the page's real address and the I/O id
/// [OFW-4.93 lv1 a:0x2D6478-0x2D6494]. The state keeps the logical
/// partition address that the call gave, because CellGov's hypervisor
/// does not keep lv1's real address of each page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct IoPageTableEntry {
    /// The page that the entry maps.
    pub page: IoPage,
    /// The logical partition address, from r5.
    pub lpar_address: u64,
    /// The I/O id, from r6.
    pub io_id: u64,
    /// The IOPTE flags, from r7.
    pub flags: u64,
}

/// Fields 1 to 5: the segment, the page, the logical partition address,
/// the I/O id and the flags.
impl LaneValue for IoPageTableEntry {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.page.segment);
        lanes.lane(2, 0, self.page.page);
        lanes.lane(3, 0, self.lpar_address);
        lanes.lane(4, 0, self.io_id);
        lanes.lane(5, 0, self.flags);
    }
}

/// The call at a firmware whose worker no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a put_iopte at a firmware whose lv1 worker is not read");

/// The call with an I/O id whose owner lv1's table of I/O ids gives.
const OTHER_IO_ID: UnmodelledError = UnmodelledError::new(
    "a put_iopte with an I/O id other than 1, whose owner lv1's table of I/O ids gives",
);

/// The call for a segment above the segments that `allocate_io_segment`
/// gives.
const OTHER_SEGMENT: UnmodelledError = UnmodelledError::new(
    "a put_iopte in a segment above 7, whose holder the device bus state does not keep",
);

/// The call that maps memory outside the partition memory that CellGov
/// holds.
const OTHER_MEMORY: UnmodelledError = UnmodelledError::new(
    "a put_iopte of a logical partition address outside the real mode region and the \
     allocated regions",
);

/// The call that maps the real mode region with an I/O page above 4 KB.
const REAL_MODE_PAGE_SIZE: UnmodelledError = UnmodelledError::new(
    "a put_iopte that maps the real mode region with an I/O page above 4 KB, which lv1 refuses \
     when the region's pages are smaller, and no read gives their size",
);

/// The page shift of the smallest I/O page, 4 KB. No region has smaller
/// pages.
const MIN_PAGE_SHIFT: u64 = ALLOCATE_MEMORY_PAGE_SIZE_EXP_MIN;

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 15 writes the I/O page table entry for bus address r4 of I/O address space r3.
///
/// The entry maps the page to logical partition address r5 for I/O id r6. If r7 sets no page protection bit, the call clears the entry. CellGov clears r4 to r10, which lv1 leaves with stack data.
///
/// The model assumes that each segment up to 7 is free unless the partition holds it. An entry in a free segment gets [`PUT_IOPTE_NO_ENTRY_R3`].
///
/// The model also assumes that lv1 finds a region of the partition for each address in the real
/// mode region or in an allocated region, and that the region gives the page's real address.
///
/// The call is a refusal if:
/// - no image read shows the worker for `firmware`;
/// - r6 differs from [`PUT_IOPTE_FREE_IO_ID`];
/// - the segment is above 7;
/// - the entry maps memory outside the real mode region and the allocated regions;
/// - the entry maps the real mode region with a page above 4 KB.
///
/// Facts: `hcall:put_iopte`, `topic:lv1.device_bus.iopte_write_function`,
/// `topic:lv1.device_bus.iopte_segment_write_function`,
/// `lv1.memory.allocated_memory_region.8`,
/// `topic:lv1.device_bus.kernel_s_iopte_calls`.
pub(crate) fn put_iopte(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &DeviceBusState,
    memory: &MemoryState,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| put_iopte_worker(fw).is_some()) else {
        return UNREAD_FIRMWARE.refusal(request);
    };
    let (space, address, lpar_address) = (request.r(3), request.r(4), request.r(5));
    let (io_id, flags) = (request.r(6), request.r(7));
    if let Some(r3) = put_iopte_check_r3(space, address, io_id, flags) {
        return lv1_answer(r3);
    }
    if io_id != PUT_IOPTE_FREE_IO_ID {
        return OTHER_IO_ID.refusal(request);
    }
    let index = io_segment_index(address);
    if index > IO_SEGMENT_INDEX_MAX {
        return OTHER_SEGMENT.refusal(request);
    }
    let Some(segment) = state.io_segments().find(|segment| segment.index == index) else {
        return lv1_answer(PUT_IOPTE_NO_ENTRY_R3);
    };
    let offset = address & ((1 << IO_SEGMENT_SHIFT) - 1);
    let page_size = 1u64 << segment.page_shift;
    if lpar_address & (page_size - 1) != 0 || offset >= segment.size {
        return lv1_answer(PUT_IOPTE_ADDRESS_R3);
    }
    let page = IoPage {
        segment: index,
        page: offset >> segment.page_shift,
    };
    let change = if flags & IOPTE_PP_MASK == 0 {
        DeviceBusChange::IoPageTableEntryCleared(page)
    } else {
        let allocated = memory.regions().iter().find(|region| {
            lpar_address
                .checked_sub(region.lpar_address)
                .is_some_and(|offset| offset < region.size)
        });
        if allocated.is_some_and(|region| segment.page_shift > u64::from(region.page_size_exp)) {
            return lv1_answer(PUT_IOPTE_PAGE_SIZE_R3);
        }
        if !in_partition_memory(firmware, memory, lpar_address, page_size) {
            return OTHER_MEMORY.refusal(request);
        }
        if allocated.is_none() && segment.page_shift > MIN_PAGE_SHIFT {
            return REAL_MODE_PAGE_SIZE.refusal(request);
        }
        DeviceBusChange::IoPageTableEntryWritten(IoPageTableEntry {
            page,
            lpar_address,
            io_id,
            flags,
        })
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(change);
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/iopte_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/iopte_page_size_tests.rs"]
mod page_size_tests;
