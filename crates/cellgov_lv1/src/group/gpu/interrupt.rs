//! Hypercall 227, `gpu_context_intr`: lv1 gives the interrupt causes of a
//! GPU context, and clears them.
//!
//! The handler answers the call at 4.93.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::GPU_CONTEXT_INTR;
use cellgov_ps3_abi::lv1::gpu::{
    gpu_context_handle_slot, gpu_context_intr_handler, GPU_CONTEXT_INTR_R3, GPU_DRIVER_INFO_CAUSES,
};

use super::{storage, GpuChange, GpuState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_CONTEXT_INTR,
    name: "gpu_context_intr",
    cost: None,
    handler: |request, input| {
        let taken = take_causes(request, input.firmware, input.groups.gpu(), input.storage);
        storage::with_writes(taken, None, request, input.storage)
    },
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_context_intr at a firmware whose lv1 handler is not read");

/// Gives the interrupt causes of a GPU context (hypercall 227).
///
/// On success, r3 is 0 and r4 holds the causes, and the answer carries a
/// change that clears them. With no GPU open, or a handle that names no
/// context, r3 is [`GPU_CONTEXT_INTR_R3`] and r4 is 0. The answer clears r5
/// to r10.
///
/// A display event, a flip operation and a completed flip each raise a cause
/// of their head; see
/// [`raise_causes`](super::display_event::raise_causes). The model raises no
/// other cause.
///
/// # Errors
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - a device owns a byte of the cause word in the driver info block.
///
/// Facts: `hcall:gpu_context_intr`, `topic:lv1.gpu.interrupt_causes`.
pub(crate) fn take_causes(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &GpuState,
    memory: &GuestMemory,
) -> HypercallDisposition {
    if firmware.and_then(gpu_context_intr_handler).is_none() {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let slot = gpu_context_handle_slot(request.r(3));
    let Some(control) = state.controls().get(&slot) else {
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
            GPU_CONTEXT_INTR_R3,
            [],
        ));
    };
    // lv1 loads the word that the block holds, which the partition can store
    // to [OFW-4.93 lv1 a:0x212D24-0x212D34].
    let causes = match storage::block_bytes(memory, slot, GPU_DRIVER_INFO_CAUSES) {
        Ok(word) => word.map_or(control.interrupt_causes, u32::from_be_bytes),
        Err(unread) => return unread.refusal(request),
    };
    let mut answer = HypercallAnswer::success([u64::from(causes)]);
    answer.push_change(GpuChange::InterruptCausesSet { slot, causes: 0 });
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/interrupt_tests.rs"]
mod tests;
