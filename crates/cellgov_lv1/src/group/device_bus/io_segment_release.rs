//! Hypercall 117, `release_io_segment`: lv1 releases an I/O segment that
//! `allocate_io_segment` gave the partition.
//!
//! See [`cellgov_ps3_abi::lv1::device_bus`] for lv1's path.

use cellgov_ps3_abi::lv1::call::RELEASE_IO_SEGMENT;
use cellgov_ps3_abi::lv1::device_bus::{
    io_segment_index, io_segment_release_check_r3, io_segment_release_worker, IO_SEGMENT_INDEX_MAX,
    IO_SEGMENT_RELEASE_NO_ENTRY_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::{DeviceBusChange, DeviceBusState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: RELEASE_IO_SEGMENT,
    name: "release_io_segment",
    cost: None,
    handler: |request, input| release_segment(request, input.firmware, input.groups.device_bus()),
}];

/// The call at a firmware whose worker no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a release_io_segment at a firmware whose lv1 worker is not read");

/// The call for a segment above the segments that `allocate_io_segment`
/// gives.
const OTHER_SEGMENT: UnmodelledError = UnmodelledError::new(
    "a release_io_segment of a segment above 7, whose holder the device bus state does not keep",
);

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 117 releases the I/O segment at bus address r4 of I/O address space r3.
///
/// A successful release also removes the segment's I/O page table entries. CellGov clears r4 to r10, which lv1 leaves with stack data.
///
/// lv1 refuses a free segment with r4 marked [OFW-4.93 lv1 a:0x2D8980-0x2D899C]. The model assumes that each segment up to 7 is free unless the partition holds it.
///
/// The model also assumes that lv1 finds the partition's record in the address space. Without the
/// record, lv1 answers 0 and leaves the segment held.
///
/// The model refuses segments above 7 or firmware with no known worker.
///
/// Facts: `hcall:release_io_segment`, `topic:lv1.device_bus.i_o_segment_release_function`.
pub(crate) fn release_segment(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &DeviceBusState,
) -> HypercallDisposition {
    if firmware.is_none_or(|fw| io_segment_release_worker(fw).is_none()) {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let (space, address) = (request.r(3), request.r(4));
    if let Some(r3) = io_segment_release_check_r3(space, address) {
        return lv1_answer(r3);
    }
    let index = io_segment_index(address);
    if index > IO_SEGMENT_INDEX_MAX {
        return OTHER_SEGMENT.refusal(request);
    }
    let Some(segment) = state.io_segments().find(|segment| segment.index == index) else {
        return lv1_answer(IO_SEGMENT_RELEASE_NO_ENTRY_R3);
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(DeviceBusChange::IoSegmentReleased(segment));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/io_segment_release_tests.rs"]
mod tests;
