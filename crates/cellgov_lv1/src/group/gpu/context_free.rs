//! Hypercall 218, `gpu_context_free`: lv1 frees one of the GPU contexts of
//! the calling partition.
//!
//! The handler answers the call at 4.93.

use cellgov_ps3_abi::lv1::call::GPU_CONTEXT_FREE;
use cellgov_ps3_abi::lv1::gpu::{
    gpu_context_free_handler, gpu_context_handle_slot, GPU_CONTEXT_FREE_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::device::{pause_and_resume_fifo, pause_fifo, resume_fifo};
use super::display_event::no_event_is_due;
use super::{outlet, storage, GpuChange, GpuState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_CONTEXT_FREE,
    name: "gpu_context_free",
    cost: None,
    handler: |request, input| {
        let mut freed = free(request, input.firmware, input.groups.gpu());
        if let HypercallDisposition::Answered(answer) = &mut freed {
            if answer.r3 == zero_extended(LV1_SUCCESS) {
                let slot = gpu_context_handle_slot(request.r(3));
                if let Err(missing) = outlet::destruct_for_context(answer, slot, request, input) {
                    return missing.refusal(request);
                }
            }
        }
        storage::with_writes(freed, None, request, input.storage)
    },
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_context_free at a firmware whose lv1 handler is not read");

/// The free of a context while a display event or the end of a flip timer is
/// due.
pub(super) const EVENT_DUE: UnmodelledError = UnmodelledError::new(
    "a gpu_context_free of a context after the time of a display event or of the end of a flip \
     timer that CellGov did not give yet: lv1 handles that event before the call",
);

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
/// The registered handler adds the destruction of the context's irq
/// outlet, and the 0xFF bytes that lv1 writes in the driver info block.
///
/// lv1 also does these steps, which the model does not do:
/// - It stops the context's channel in the GPU registers and releases its
///   DMA objects.
/// - It writes GPU registers for the cursors that it hides, and after the
///   last context.
///
/// # Errors
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the call frees a context, and an event is due; see [`no_event_is_due`].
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
    let paused = state.device().map(|device| pause_fifo(device.fifo_pauses));
    let (mut answer, pauses) = if state.contexts().contains_key(&slot) {
        if let Err(missing) = no_event_is_due(state, request.tick, EVENT_DUE) {
            return missing.refusal(request);
        }
        let mut answer = HypercallAnswer::success([]);
        answer.push_change(GpuChange::ContextFreed { slot });
        // The destructor also pauses and resumes the FIFO, in pairs inside
        // the pause of the handler [OFW-4.93 lv1 a:0x215328-0x215554]. One
        // pair stands for all of them, because a later pair keeps the count
        // that the first one leaves.
        let resumed = paused.map(|count| resume_fifo(pause_and_resume_fifo(count)));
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
