//! Hypercall 228, `gpu_attribute`: lv1 runs one operation on the GPU,
//! with no context.
//!
//! The handler answers the operations that the 4.93 kernel sends, at 4.93.
//! [`GPU_IDLE_CHECK`] is a refusal, and so is each operation that lv1 has
//! and that the kernel does not send.

use cellgov_ps3_abi::lv1::call::GPU_ATTRIBUTE;
use cellgov_ps3_abi::lv1::gpu::*;
use cellgov_time::GuestTicks;

use super::display::GpuDisplay;
use super::display_event::{no_display_event_is_due, no_event_is_due};
use super::display_frequency::couple;
use super::{GpuChange, GpuDevice, GpuState};
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_ATTRIBUTE,
    name: "gpu_attribute",
    cost: None,
    handler: |request, input| attribute(request, input.firmware, input.groups.gpu()),
}];

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_attribute at a firmware whose lv1 handler is not read");

const IDLE_CHECK: UnmodelledError = UnmodelledError::new(
    "a gpu_attribute operation 0x105, which checks in GPU registers 0x400300, 0x400700, 0x400760 \
     and 0x400764 whether the GPU is idle",
);

/// An operation that lv1 has and the 4.93 kernel does not send.
const UNSENT_OPERATION: UnmodelledError = UnmodelledError::new(
    "a gpu_attribute operation from 0x400 to 0x403 or 0x600, which the 4.93 kernel does not send",
);

/// The output of a head while a display event or the end of a flip timer is
/// due.
pub(super) const EVENT_DUE_BEFORE_OUTPUT: UnmodelledError = UnmodelledError::new(
    "a gpu_attribute operation 1, which sets the output of a head, after the time of a display \
     event or of the end of a flip timer that CellGov did not give yet: lv1 handles that event \
     before the call",
);

/// The flip check of a head while a display event is due.
pub(super) const EVENT_DUE_BEFORE_FLIP_CHECK: UnmodelledError = UnmodelledError::new(
    "a gpu_attribute operation 2, which sets the flip check of a head, after the time of a display \
     event that CellGov did not give yet: lv1 handles that event before the call",
);

/// The r3 and the change of an answer.
type Outcome = (u64, Option<GpuChange>);

/// lv1's refusal of an argument.
const REFUSED: Outcome = (GPU_ATTRIBUTE_R3, None);

/// The r3 of a success, with the display settings after the call.
fn display_set(display: GpuDisplay) -> Outcome {
    (0, Some(GpuChange::DisplaySet(display)))
}

/// The index of the head that the low word of `value` names.
fn find_head(value: u64) -> Option<usize> {
    Some(value as u32 as usize).filter(|&head| head < GPU_HEADS)
}

/// Sets the output of the head in r4 to the low word of r5.
fn set_output(request: &HypercallRequest, mut display: GpuDisplay) -> Outcome {
    let output = request.r(5) as u32;
    match find_head(request.r(4)) {
        Some(head) if output < GPU_DISPLAY_OUTPUTS => {
            display.outputs[head] = output;
            display_set(display)
        }
        _ => REFUSED,
    }
}

/// Sets the flip check of the head in r4. It is off when the low word of r5
/// is 0.
fn set_flip_check(request: &HypercallRequest, mut display: GpuDisplay) -> Outcome {
    let Some(head) = find_head(request.r(4)) else {
        return REFUSED;
    };
    display.flip_checks[head] = request.r(5) as u32 != 0;
    display_set(display)
}

/// Writes the low word of r5 in the register that all 64 bits of r4 name.
fn set_register_88280(request: &HypercallRequest, mut display: GpuDisplay) -> Outcome {
    let index = request.r(4);
    if !gpu_register_88280_is_writable(index) {
        return (GPU_ATTRIBUTE_UNKNOWN_R3, None);
    }
    display
        .registers_88280
        .insert(index as u32, request.r(5) as u32);
    display_set(display)
}

/// Couples the flips of the two display heads for a nonzero r4, or uncouples
/// them.
fn set_coupled(request: &HypercallRequest, state: &GpuState) -> HypercallDisposition {
    let changes = match couple(request.r(4) != 0, request.tick, state) {
        Ok(changes) => changes,
        Err(missing) => return missing.refusal(request),
    };
    let mut answer = HypercallAnswer::success([]);
    for change in changes {
        answer.push_change(change);
    }
    HypercallDisposition::Answered(answer)
}

/// The value that the low word of r5 names, for the head in r4.
fn query(
    request: &HypercallRequest,
    state: &GpuState,
    device: &GpuDevice,
    display: &GpuDisplay,
) -> u64 {
    let Some(head) = find_head(request.r(4)) else {
        return GPU_QUERY_NO_HEAD;
    };
    let [frequency, second] = state.display_frequency().numbers[head];
    match request.r(5) as u32 {
        GPU_QUERY_FREQUENCY => u64::from(frequency),
        GPU_QUERY_SECOND_FREQUENCY => u64::from(second),
        GPU_QUERY_FLIP_MODE => u64::from(device.heads[head].flip_mode),
        GPU_QUERY_OUTPUT => u64::from(display.outputs[head]),
        _ => 0,
    }
}

/// Runs one operation on the GPU (hypercall 228).
///
/// All 64 bits of r3 name the operation. On success, r3 is 0 and the answer
/// carries the change. [`GPU_DISPLAY_QUERY`] returns its value in r3. The
/// answer clears r4 to r10.
///
/// The failures give these r3 values:
/// - With no GPU open, r3 is [`GPU_ATTRIBUTE_R3`].
/// - After that check, an r3 that names no operation gets
///   [`GPU_ATTRIBUTE_UNKNOWN_R3`].
/// - A head above 1 or an output above 1 gets [`GPU_ATTRIBUTE_R3`]. The
///   query gives [`GPU_QUERY_NO_HEAD`], and [`GPU_DISPLAY_HEAD_STOP`] gives
///   0.
/// - A register that [`gpu_register_88280_is_writable`] refuses gets
///   [`GPU_ATTRIBUTE_UNKNOWN_R3`].
///
/// lv1 also refuses some [`GPU_REGISTER_88280`] writes of a partition whose
/// object holds a nonzero byte at +153. The byte is 0 for the GameOS
/// partition, so the model does not make that check.
///
/// The model makes these assumptions:
/// - lv1's GPU state word holds 0. A nonzero word needs a `gpu_open` that
///   CellGov refuses.
/// - lv1's settings table holds the values of lv1's default text. The
///   operations 0x500 to 0x502 then name no operation.
///
/// lv1 also writes the GPU registers of the new state. The state holds the
/// values, and CellGov models no GPU register. So [`GPU_DISPLAY_STOP`] and
/// [`GPU_DISPLAY_HEAD_STOP`] change nothing here. An uncoupling also sets
/// the stored flip mode of each head again; see [`couple`].
///
/// # Errors
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the call is an uncoupling that [`couple`] refuses;
/// - the call sets an output, and an event is due; see [`no_event_is_due`];
/// - the call sets a flip check, and a display event is due; see
///   [`no_display_event_is_due`];
/// - the partition holds a GPU open, and r3 is [`GPU_IDLE_CHECK`] or one of
///   [`GPU_ATTRIBUTE_UNSENT_OPERATIONS`].
///
/// Facts: `hcall:gpu_attribute`, `topic:lv1.gpu.display_object`,
/// `topic:lv1.gpu.device_checks`.
pub(crate) fn attribute(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &GpuState,
) -> HypercallDisposition {
    if firmware.and_then(gpu_attribute_handler).is_none() {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let (Some(device), Some(display)) = (state.device(), state.display()) else {
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(GPU_ATTRIBUTE_R3, []));
    };
    let (r3, change) = match request.r(3) {
        GPU_DISPLAY_OUTPUT => set_output(request, display.clone()),
        GPU_DISPLAY_FLIP_CHECK => set_flip_check(request, display.clone()),
        GPU_DISPLAY_COUPLED => return set_coupled(request, state),
        GPU_REGISTER_88280 => set_register_88280(request, display.clone()),
        GPU_DISPLAY_QUERY => (query(request, state, device, display), None),
        GPU_DISPLAY_STOP | GPU_DISPLAY_HEAD_STOP => (0, None),
        GPU_IDLE_CHECK => return IDLE_CHECK.refusal(request),
        operation if GPU_ATTRIBUTE_UNSENT_OPERATIONS.contains(&operation) => {
            return UNSENT_OPERATION.refusal(request);
        }
        _ => (GPU_ATTRIBUTE_UNKNOWN_R3, None),
    };
    let mut answer = HypercallAnswer::lv1_status(r3, []);
    // lv1 gives 0 for a head above 1 too, and then stops nothing.
    let stops = match request.r(3) {
        GPU_DISPLAY_STOP => true,
        GPU_DISPLAY_HEAD_STOP => find_head(request.r(4)).is_some(),
        _ => false,
    };
    if stops {
        answer = answer.assuming(unmodelled("the stop of a display output"));
    }
    if let Some(change) = change {
        if let Err(missing) = no_due_event_reads(request.r(3), state, request.tick) {
            return missing.refusal(request);
        }
        answer.push_change(change);
    }
    HypercallDisposition::Answered(answer)
}

/// Fails with the refusal of `operation` at `tick` when an event that reads
/// what the operation changes is due.
fn no_due_event_reads(
    operation: u64,
    state: &GpuState,
    tick: GuestTicks,
) -> Result<(), UnmodelledError> {
    match operation {
        // lv1 also reads the output of a head at the end of its flip timer
        // [OFW-4.93 lv1 a:0x2247C0-0x2247E4].
        GPU_DISPLAY_OUTPUT => no_event_is_due(state, tick, EVENT_DUE_BEFORE_OUTPUT),
        GPU_DISPLAY_FLIP_CHECK => no_display_event_is_due(state, tick, EVENT_DUE_BEFORE_FLIP_CHECK),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "tests/gpu_attribute_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/gpu_attribute_console_tests.rs"]
mod console_tests;
