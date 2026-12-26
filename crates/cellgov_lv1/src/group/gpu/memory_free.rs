//! Hypercall 216, `gpu_memory_free`: lv1 frees one of the GPU memory
//! allocations of the calling partition.
//!
//! The handler answers the call at 4.93.

use cellgov_ps3_abi::lv1::call::GPU_MEMORY_FREE;
use cellgov_ps3_abi::lv1::gpu::{
    gpu_memory_free_handler, gpu_memory_handle_slot, GPU_MEMORY_FREE_IN_USE_R3, GPU_MEMORY_FREE_R3,
};

use super::device::pause_and_resume_fifo;
use super::{GpuChange, GpuState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_MEMORY_FREE,
    name: "gpu_memory_free",
    cost: None,
    handler: |request, input| free(request, input.firmware, input.groups.gpu()),
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_memory_free at a firmware whose lv1 handler is not read");

/// Frees a GPU memory allocation (hypercall 216).
///
/// On success, r3 is 0, and the state changes as [`GpuChange::MemoryFreed`]
/// says. With no GPU open, or a handle that names no allocation, r3 is
/// [`GPU_MEMORY_FREE_R3`]. While a context uses the allocation, r3 is
/// [`GPU_MEMORY_FREE_IN_USE_R3`]. The answer clears r4 to r10.
///
/// The model assumes that lv1's GPU state word holds 0 or 1.
///
/// The model has no `LV1_NO_ENTRY` failure. lv1 gives it for an allocation
/// with a unit that its unit map does not mark as taken.
///
/// lv1 also clears GPU registers for each unit of the r7 resource that the
/// allocation held. The model does not do this step.
///
/// # Errors
///
/// The call is a refusal when no lv1 image read shows the handler for
/// `firmware`.
///
/// Facts: `hcall:gpu_memory_free`, `topic:lv1.gpu.memory_free_function`.
pub(crate) fn free(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &GpuState,
) -> HypercallDisposition {
    if firmware.and_then(gpu_memory_free_handler).is_none() {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let failed = |r3| HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []));
    let slot = gpu_memory_handle_slot(request.r(3));
    let Some(device) = state
        .device()
        .filter(|_| state.memory_allocations().contains_key(&slot))
    else {
        return failed(GPU_MEMORY_FREE_R3);
    };
    if state
        .contexts()
        .values()
        .any(|context| context.memory_slot == slot)
    {
        return failed(GPU_MEMORY_FREE_IN_USE_R3);
    }
    let mut answer = HypercallAnswer::success([]);
    answer.push_change(GpuChange::MemoryFreed { slot });
    // lv1 pauses and resumes the FIFO around the register writes
    // [OFW-4.93 lv1 a:0x212704] [OFW-4.93 lv1 a:0x212A30].
    answer.push_change(GpuChange::FifoPausesSet(pause_and_resume_fifo(
        device.fifo_pauses,
    )));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/memory_free_tests.rs"]
mod tests;
