//! The flip methods that lv1 runs for a GPU channel: a flip and a queued flip.
//!
//! The object 0xCAFEBABE has no engine behind it. When a channel meets a
//! method of the object, the GPU interrupts lv1. lv1 stops the FIFO, runs the
//! method, and lets the channel go on with the next method.
//!
//! lv1 calls the function that the same operation of `gpu_context_attribute`
//! calls, and drops its r3. So [`method_entry`] sends the request of that
//! operation to the handler of the hypercall. No thread makes the call, so a
//! thread that the method signals gets its interrupt as for a device event.
//!
//! Facts: `lv1.gpu.fifo_interrupts.software_method`, `topic:lv1.gpu.flips`.

use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::GPU_CONTEXT_ATTRIBUTE;
use cellgov_ps3_abi::lv1::gpu::{gpu_context_handle, gpu_flip_method, GPU_FLIP_NONE};
use cellgov_time::GuestTicks;

use super::display_event::{event_head, with_returns};
use super::GpuState;
use crate::answer::{HypercallDisposition, HypercallRefusal, UnmodelledError};
use crate::device_interrupt::DeviceInterruptAnswer;
use crate::group::hypercall::HandlerInput;
use crate::group::state::StateChange;
use crate::interprocessor::RunningThreads;
use crate::request::HypercallRequest;
use crate::return_path::SavedMsrs;

/// A method of lv1's own object that a GPU channel met.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuSoftwareMethod {
    /// The slot of the context.
    pub slot: u32,
    /// The method.
    pub method: u16,
    /// The argument.
    pub argument: u32,
    /// The unit that the memory writes carry.
    pub unit: UnitId,
    /// The guest time at which lv1 runs the method.
    pub tick: GuestTicks,
    /// The highest time base that any unit read before the method.
    pub time_base: u64,
}

/// lv1's answer to a [`GpuSoftwareMethod`] is a case that the model does not
/// cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("CellGov does not model lv1's answer: {what}")]
pub struct GpuSoftwareMethodError {
    /// The case that the model does not cover.
    pub what: &'static str,
}

impl From<UnmodelledError> for GpuSoftwareMethodError {
    fn from(error: UnmodelledError) -> Self {
        Self { what: error.what }
    }
}

impl GpuState {
    /// Whether the next display event completes a flip or sets the timer of
    /// one. The value is `false` when no event comes, and for a flip of a head
    /// that does not show the driven output.
    ///
    /// Facts: `lv1.gpu.flips.function`, `lv1.gpu.display_event.output_head`.
    pub fn flip_waits_for_display_event(&self) -> bool {
        self.next_display_event().is_some()
            && event_head(self).is_some_and(|head| self.flips().heads[head].next != GPU_FLIP_NONE)
    }
}

/// A method that is no flip.
const NO_FLIP: UnmodelledError =
    UnmodelledError::new("a method of lv1's own object that is no flip and no queued flip");

/// A refusal of the handler other than an unmodelled input.
const REFUSED_CALL: UnmodelledError =
    UnmodelledError::new("a flip method whose gpu_context_attribute operation has no answer");

/// What lv1 does for `method`, with the group changes that the hypervisor
/// applies.
///
/// # Errors
///
/// The function fails in these cases:
/// - the method is no flip and no queued flip;
/// - the hypercall handler refuses the operation;
/// - the return of a woken or signalled thread is a case that the model does
///   not cover;
/// - a register file of the memory cannot settle the writes.
///
/// # Panics
///
/// Panics in a debug build when the slot of the method holds no context.
pub(crate) fn method_entry(
    method: &GpuSoftwareMethod,
    input: &HandlerInput<'_>,
    msrs: &SavedMsrs,
    running: &RunningThreads,
) -> Result<(DeviceInterruptAnswer, Vec<StateChange>), UnmodelledError> {
    debug_assert!(
        input.groups.gpu().contexts().contains_key(&method.slot),
        "slot {} has a channel and no context, and lv1 stops at a flip method there",
        method.slot
    );
    let (operation, head) = gpu_flip_method(method.method).ok_or(NO_FLIP)?;
    let mut inputs = [0; 8];
    inputs[0] = gpu_context_handle(method.slot);
    inputs[1] = u64::from(operation);
    inputs[2] = u64::from(head);
    inputs[3] = u64::from(method.argument);
    let request = HypercallRequest {
        unit: method.unit,
        number: GPU_CONTEXT_ATTRIBUTE,
        inputs,
        pc: 0,
        lr: 0,
        thread: None,
        problem_state: false,
        tick: method.tick,
        time_base: method.time_base,
    };
    match crate::handlers::dispatch(&request, input) {
        HypercallDisposition::Answered(answer) => {
            let (groups, memory) = (input.groups, input.storage);
            with_returns(answer, input.firmware, groups, memory, msrs, running)
        }
        HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) => {
            Err(UnmodelledError::new(what))
        }
        HypercallDisposition::Refused(_) => Err(REFUSED_CALL),
    }
}

#[cfg(test)]
#[path = "tests/software_method_tests.rs"]
mod tests;
