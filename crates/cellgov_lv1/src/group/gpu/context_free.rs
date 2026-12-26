//! Hypercall 218, `gpu_context_free`: lv1 frees one of the GPU contexts of
//! the calling partition.
//!
//! The handler answers the call at 4.93.

use cellgov_ps3_abi::lv1::call::GPU_CONTEXT_FREE;
use cellgov_ps3_abi::lv1::gpu::{
    gpu_context_free_handler, gpu_context_handle_slot, GPU_CONTEXT_FREE_R3,
};

use super::{GpuChange, GpuState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_CONTEXT_FREE,
    name: "gpu_context_free",
    cost: None,
    handler: |request, input| free(request, input.firmware, input.groups.gpu()),
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_context_free at a firmware whose lv1 handler is not read");

/// Frees a GPU context (hypercall 218).
///
/// On success, r3 is 0, and the state loses what [`GpuChange::ContextFreed`]
/// names. With no GPU open, or a handle that names no context, r3 is
/// [`GPU_CONTEXT_FREE_R3`]. The answer clears r4 to r10.
///
/// With the GPU open, lv1 pauses the FIFO before it looks for the context,
/// and resumes it only after a free. A call that names no context then
/// leaves one more pause in the count.
///
/// The model assumes that lv1's GPU state word holds 0. A nonzero word
/// needs a `gpu_open` that CellGov refuses.
///
/// lv1 also does these steps, which the model does not do:
/// - It fills the start of the driver info block with 0xFF. CellGov holds
///   no storage for that block.
/// - It releases the irq outlet of the context.
/// - It stops the context's channel in the GPU registers and releases its
///   DMA objects.
/// - It writes GPU registers for the bits 0x80, 0x100 and 0x200 of the
///   system mode, for the cursors that it hides, and after the last
///   context.
///
/// # Errors
///
/// The call is a refusal when no lv1 image read shows the handler for
/// `firmware`.
///
/// Facts: `hcall:gpu_context_free`, `topic:lv1.gpu.context_destructor`.
pub(crate) fn free(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &GpuState,
) -> HypercallDisposition {
    if firmware.and_then(gpu_context_free_handler).is_none() {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let slot = gpu_context_handle_slot(request.r(3));
    let paused = state
        .device()
        .map(|device| device.fifo_pauses.wrapping_add(1));
    let (mut answer, pauses) = if state.contexts().contains_key(&slot) {
        let mut answer = HypercallAnswer::success([]);
        answer.push_change(GpuChange::ContextFreed { slot });
        // The destructor also pauses and resumes the FIFO, in pairs inside
        // the pause of the handler [OFW-4.93 lv1 a:0x215328-0x215554]. One
        // pair stands for all of them, because a later pair keeps the count
        // that the first one leaves. A resume keeps a count that a pause
        // wrapped to 0 [OFW-4.93 lv1 a:0x21B714-0x21B734].
        let resumed = paused.map(|count| {
            let destroyed = count.wrapping_add(1).saturating_sub(1);
            destroyed.saturating_sub(1)
        });
        (answer, resumed)
    } else {
        (HypercallAnswer::lv1_status(GPU_CONTEXT_FREE_R3, []), paused)
    };
    if let Some(count) = pauses {
        answer.push_change(GpuChange::FifoPausesSet(count));
    }
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/context_free_tests.rs"]
mod tests;
