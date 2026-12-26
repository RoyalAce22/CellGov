//! Hypercall 227, `gpu_context_intr`: lv1 gives the interrupt causes of a
//! GPU context, and clears them.
//!
//! The handler answers the call at 4.93.

use cellgov_ps3_abi::lv1::call::GPU_CONTEXT_INTR;
use cellgov_ps3_abi::lv1::gpu::{
    gpu_context_handle_slot, gpu_context_intr_handler, GPU_CONTEXT_INTR_R3,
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
        let taken = take_causes(request, input.firmware, input.groups.gpu());
        storage::with_writes(taken, None, request, input.storage)
    },
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_context_intr at a firmware whose lv1 handler is not read");

/// The call for a context whose cause word holds 0.
const NO_CAUSE: UnmodelledError = UnmodelledError::new(
    "a gpu_context_intr of a context with no interrupt cause: lv1 raises causes for display head \
     interrupts and for other GPU events that CellGov does not model",
);

/// Gives the interrupt causes of a GPU context (hypercall 227).
///
/// On success, r3 is 0 and r4 holds the causes, and the answer carries a
/// change that clears them. With no GPU open, or a handle that names no
/// context, r3 is [`GPU_CONTEXT_INTR_R3`] and r4 is 0. The answer clears r5
/// to r10.
///
/// The model has no event that raises a cause. An event that raises one
/// must set its bit with [`GpuChange::InterruptCausesSet`].
///
/// # Errors
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the context has no cause.
///
/// Facts: `hcall:gpu_context_intr`, `topic:lv1.gpu.interrupt_causes`.
pub(crate) fn take_causes(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &GpuState,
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
    if control.interrupt_causes == 0 {
        return NO_CAUSE.refusal(request);
    }
    let mut answer = HypercallAnswer::success([u64::from(control.interrupt_causes)]);
    answer.push_change(GpuChange::InterruptCausesSet { slot, causes: 0 });
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/interrupt_tests.rs"]
mod tests;
