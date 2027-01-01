//! Hypercall 221, `gpu_context_iomap`: lv1 maps memory of the calling
//! partition in the I/O window of one of its GPU contexts.
//!
//! The handler answers the call at 4.93; see
//! [`cellgov_ps3_abi::lv1::gpu::GpuIoWindow`].

use cellgov_ps3_abi::lv1::call::GPU_CONTEXT_IOMAP;
use cellgov_ps3_abi::lv1::device_bus::{
    io_segment_index, put_iopte_check_r3, IOPTE_PP_MASK, IO_SEGMENT_SHIFT, PUT_IOPTE_FREE_IO_ID,
};
use cellgov_ps3_abi::lv1::gpu::{
    gpu_context_handle_slot, gpu_context_io_page_shift, gpu_context_io_window,
    gpu_context_iomap_handler, GPU_CONTEXT_IOMAP_DEFAULT_FLAGS, GPU_CONTEXT_IOMAP_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::{GpuChange, GpuState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::device_bus::{IoPage, IoPageTableEntry};
use crate::group::hypercall::Hypercall;
use crate::group::memory::region::MemoryState;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_CONTEXT_IOMAP,
    name: "gpu_context_iomap",
    cost: None,
    handler: |request, input| {
        iomap(
            request,
            input.firmware,
            input.groups.gpu(),
            input.groups.memory().regions(),
        )
    },
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_context_iomap at a firmware whose lv1 handler is not read");

/// The call whose offset plus size wraps to a sum inside the window, which
/// passes lv1's check of the window [OFW-4.93 lv1 a:0x213A00-0x213A0C].
const WRAPPED_RANGE: UnmodelledError = UnmodelledError::new(
    "a gpu_context_iomap whose offset plus size wraps past 2^64 to a sum inside the context's I/O \
     window, for which lv1 takes pages outside that window",
);

/// The call that maps memory outside the regions of `allocate_memory`.
const OTHER_MEMORY: UnmodelledError = UnmodelledError::new("a gpu_context_iomap")
    .when("the memory is outside the regions of allocate_memory")
    .needs("a read of its lv1 address translation");

/// Why lv1 or the model writes no page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
enum PageError {
    /// lv1's IOPTE write function refuses the page.
    #[error("lv1's IOPTE write function refuses the page")]
    Refused,
    /// The model does not know lv1's answer for the page.
    #[error(transparent)]
    Unmodelled(#[from] UnmodelledError),
}

/// The change that lv1's IOPTE write function makes for the page at the
/// bus address `address`.
///
/// The I/O segment that holds the page gives the page size. That size
/// differs from the page size of the calling context when a later context
/// with another page size took the segment.
///
/// Facts: `topic:lv1.device_bus.iopte_write_function`,
/// `topic:lv1.device_bus.iopte_segment_write_function`,
/// `lv1.memory.allocated_memory_region.8`.
fn page_change(
    address: u64,
    lpar_address: u64,
    flags: u64,
    state: &GpuState,
    memory: &MemoryState,
) -> Result<GpuChange, PageError> {
    if put_iopte_check_r3(0, address, PUT_IOPTE_FREE_IO_ID, flags).is_some() {
        return Err(PageError::Refused);
    }
    let segment = state
        .io_segments()
        .get(&io_segment_index(address))
        .ok_or(PageError::Refused)?;
    if lpar_address & ((1 << segment.page_shift) - 1) != 0 {
        return Err(PageError::Refused);
    }
    let offset = address & ((1 << IO_SEGMENT_SHIFT) - 1);
    let page = IoPage {
        segment: segment.index,
        page: offset >> segment.page_shift,
    };
    if flags & IOPTE_PP_MASK == 0 {
        return Ok(GpuChange::IoPageCleared(page));
    }
    let region = memory
        .regions()
        .iter()
        .find(|region| {
            lpar_address
                .checked_sub(region.lpar_address)
                .is_some_and(|offset| offset < region.size)
        })
        .ok_or(PageError::Unmodelled(OTHER_MEMORY))?;
    if segment.page_shift > u64::from(region.page_size_exp) {
        return Err(PageError::Refused);
    }
    Ok(GpuChange::IoPageMapped(IoPageTableEntry {
        page,
        lpar_address,
        io_id: PUT_IOPTE_FREE_IO_ID,
        flags,
    }))
}

/// Maps memory in the I/O window of a GPU context (hypercall 221).
///
/// On success, r3 is 0. Each failure gets [`GPU_CONTEXT_IOMAP_R3`]. The
/// answer clears r4 to r10. lv1 writes the pages in ascending order and
/// stops at the first page that it refuses, so a failed answer still
/// carries the changes of the pages before that page.
///
/// The model makes these assumptions:
/// - lv1's GPU state word holds 0. A nonzero word needs a `gpu_open` that
///   CellGov refuses.
/// - Outside the GPU hypercalls, no call writes or releases a segment of a
///   GPU context. `put_iopte` and `release_io_segment` refuse a segment
///   above 7.
///
/// # Errors
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the offset plus the size wraps to a sum inside the I/O window;
/// - the call maps memory outside the regions of `allocate_memory`.
///
/// Facts: `hcall:gpu_context_iomap`.
pub(crate) fn iomap(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &GpuState,
    memory: &MemoryState,
) -> HypercallDisposition {
    if firmware.and_then(gpu_context_iomap_handler).is_none() {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let answered = |r3| HypercallAnswer::lv1_status(r3, []);
    let failed = || HypercallDisposition::Answered(answered(GPU_CONTEXT_IOMAP_R3));
    let slot = gpu_context_handle_slot(request.r(3));
    let Some(context) = state.contexts().get(&slot) else {
        return failed();
    };
    let (offset, lpar_address, size) = (request.r(4), request.r(5), request.r(6));
    let flags = match request.r(7) {
        0 => GPU_CONTEXT_IOMAP_DEFAULT_FLAGS,
        flags => flags,
    };
    let page_shift = gpu_context_io_page_shift(context.system_mode);
    if (offset | lpar_address | size) & ((1 << page_shift) - 1) != 0 {
        return failed();
    }
    let window = gpu_context_io_window(slot, context.system_mode);
    // lv1 compares the 64-bit sum, which can wrap
    // [OFW-4.93 lv1 a:0x213A00-0x213A0C].
    let (end, wrapped) = offset.overflowing_add(size);
    if end > window.size {
        return failed();
    }
    if wrapped {
        return WRAPPED_RANGE.refusal(request);
    }
    let mut changes = Vec::new();
    let mut r3 = zero_extended(LV1_SUCCESS);
    for page in 0..size >> page_shift {
        let at = page << page_shift;
        let address = window.address + offset + at;
        match page_change(address, lpar_address.wrapping_add(at), flags, state, memory) {
            Ok(change) => changes.push(change),
            Err(PageError::Refused) => {
                r3 = GPU_CONTEXT_IOMAP_R3;
                break;
            }
            Err(PageError::Unmodelled(missing)) => return missing.refusal(request),
        }
    }
    let mut answer = answered(r3);
    for change in changes {
        answer.push_change(change);
    }
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/iomap_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/iomap_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/iomap_game_console_tests.rs"]
mod game_console_tests;
