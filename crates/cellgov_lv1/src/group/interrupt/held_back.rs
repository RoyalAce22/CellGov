//! The calls of this group that come after the time of an event that CellGov
//! did not give yet.
//!
//! The runtime holds a device event back while the clock of another runnable
//! unit is before it. lv1 handles the event before a later call, and CellGov
//! would handle it after the call. Four calls then give another end, so each
//! is a refusal that names itself:
//! - `configure_irq_state_bitmap` (11), because the event writes to the bitmap
//!   that the thread had at the event, and tests the mask of that bitmap;
//! - `disconnect_irq_plug_ext` (17), because an event on an object with no
//!   connection raises no plug and wakes no thread;
//! - `end_of_interrupt_ext` (30), because the event sets the pending byte that
//!   the call tests and clears;
//! - `did_update_interrupt_mask` (31) for the other thread while it is paused,
//!   because the event tests the mask that the thread had at the event.
//!
//! The events are:
//! - a display event and the end of a flip timer;
//! - the completion of a request of the disk or a command of the Blu-ray
//!   drive;
//! - a step of a type 1 SPE's program segment request.
//!
//! A mask update for a running thread, such as the caller, is no refusal. The
//! event reaches the thread before or after the call, and only the time
//! differs.
//!
//! Facts: `topic:lv1.interrupt.event_function`, `topic:lv1.interrupt.raise_function`, `topic:lv1.interrupt.end_of_interrupt_function`.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::gpu::{GPU_CAUSE_FLIP_COMPLETE, GPU_DRIVEN_OUTPUT};
use cellgov_time::GuestTicks;

use super::bitmap::IrqStateBitmapKey;
use super::event_port::EventReceivePort;
use crate::answer::{HypercallDisposition, UnmodelledError};
use crate::group::gpu::display_event::{raise_causes, waiting_flip_end};
use crate::group::gpu::GpuState;
use crate::group::hypercall::HandlerInput;
use crate::group::spe::segment_completion::signalled_by_due_steps;
use crate::request::HypercallRequest;

const BEFORE_REGISTRATION: UnmodelledError = UnmodelledError::new(
    "a configure_irq_state_bitmap for a thread after the time of an event on one of its plugs that \
     CellGov did not give yet: lv1 handles that event before the call",
);

const BEFORE_DISCONNECT: UnmodelledError = UnmodelledError::new(
    "a disconnect_irq_plug_ext of a plug after the time of an event on its port or irq outlet that \
     CellGov did not give yet: lv1 handles that event before the call",
);

const BEFORE_END: UnmodelledError = UnmodelledError::new(
    "an end_of_interrupt_ext of a plug after the time of an event on its port or irq outlet that \
     CellGov did not give yet: lv1 handles that event before the call",
);

const BEFORE_MASK_UPDATE: UnmodelledError = UnmodelledError::new(
    "a did_update_interrupt_mask for a paused thread after the time of an event on one of its \
     plugs that CellGov did not give yet: lv1 handles that event before the call",
);

/// The ports and the irq outlets that an event due by `tick` can signal.
///
/// # Errors
///
/// The function fails when a device owns a byte of a driver info block that a
/// display event reads.
fn signalled_by_due_events(
    tick: GuestTicks,
    input: &HandlerInput<'_>,
) -> Result<Vec<u64>, UnmodelledError> {
    let groups = input.groups;
    let mut ids = signalled_by_due_steps(tick, input.firmware, groups);
    let ports = (groups.storage().devices_due(tick))
        .filter_map(|device| groups.device_bus().storage_device_port(device));
    ids.extend(ports.map(|port| port.port));
    let gpu = groups.gpu();
    let causes = due_causes(tick, gpu, input.storage);
    if !causes.is_empty() {
        let masks = groups.interrupt().bitmaps().mask_history();
        ids.extend(raise_causes(
            &causes,
            gpu,
            input.storage,
            masks,
            &mut Vec::new(),
        )?);
    }
    Ok(ids)
}

/// The interrupt causes that a display event and the end of a flip timer due
/// by `tick` can raise.
///
/// A display event raises the cause of the head that shows the driven output,
/// and none when no head shows it. The end of the timer of either head
/// completes each flip that waits for a timer. A flip that waits for the
/// display event completes at the time that [`waiting_flip_end`] gives. The
/// runtime gives each event at the time that the event is due, and a timer that
/// the event sets counts from there.
///
/// In these cases the function can give a cause that no event raises by
/// `tick`, and the call is then a refusal that it does not need:
/// - the model refuses the display event;
/// - the display event sets the timer of a head again while an earlier flip of
///   either head waits for a timer.
///
/// Facts: `lv1.gpu.display_event.no_head`, `lv1.gpu.display_event.output_head`, `lv1.gpu.flips.function`, `lv1.gpu.flips.timer_end`.
fn due_causes(tick: GuestTicks, gpu: &GpuState, memory: &GuestMemory) -> Vec<u32> {
    let is_due = |event: Option<GuestTicks>| event.is_some_and(|event| event <= tick);
    // Only the first due event matters: it takes the flip, and each event
    // raises the same cause.
    let event = gpu.next_display_event().filter(|&event| event <= tick);
    let event_head = gpu
        .display()
        .filter(|_| event.is_some())
        .and_then(|display| (display.outputs.iter()).rposition(|&out| out == GPU_DRIVEN_OUTPUT));
    let flip_end = event
        .zip(event_head)
        .and_then(|(event, head)| waiting_flip_end(head, event, gpu, memory));
    // A waiting flip that ends after the event ends with a timer.
    let timer_ends = is_due(gpu.flips().next_timer()) || (is_due(flip_end) && flip_end > event);
    let mut causes = Vec::new();
    for (head, flip) in gpu.flips().heads.iter().enumerate() {
        let has_event = event_head == Some(head);
        if has_event {
            // The cause of a display event is the number of its head.
            causes.push(head as u32);
        }
        if (timer_ends && flip.waits_for_timer) || (has_event && is_due(flip_end)) {
            causes.push(GPU_CAUSE_FLIP_COMPLETE + head as u32);
        }
    }
    causes
}

/// The refusal `missing` of `request` when an event due by its tick can signal
/// an object that `reads` accepts.
fn refused(
    request: &HypercallRequest,
    input: &HandlerInput<'_>,
    missing: UnmodelledError,
    reads: impl Fn(&EventReceivePort) -> bool,
) -> Option<HypercallDisposition> {
    let ports = input.groups.interrupt().ports();
    let objects = ports.ports().values().chain(ports.outlets().values());
    let read: Vec<u64> = objects
        .filter(|object| reads(object))
        .map(|object| object.id)
        .collect();
    if read.is_empty() {
        return None;
    }
    match signalled_by_due_events(request.tick, input) {
        Ok(due) => (due.iter().any(|id| read.contains(id))).then(|| missing.refusal(request)),
        Err(error) => Some(error.refusal(request)),
    }
}

/// The thread of `object`'s plug, when it is thread r4 of the logical PPE r3.
fn thread_of(request: &HypercallRequest, object: &EventReceivePort) -> Option<IrqStateBitmapKey> {
    let [ppe_id, thread] = [3, 4].map(|register| request.r(register));
    object
        .connection
        .filter(|key| key.ppe_id == ppe_id && u64::from(key.thread) == thread)
}

/// Whether `object` is on plug r5 of thread r4 of the logical PPE r3.
fn on_plug(request: &HypercallRequest, object: &EventReceivePort) -> bool {
    thread_of(request, object).is_some() && u64::from(object.plug) == request.r(5)
}

/// The refusal of a hypercall 11 that registers a bitmap, while an event on
/// one of the thread's plugs is due.
///
/// lv1's event writes the plug's bit to the bitmap that the thread had, and
/// tests the mask of that bitmap for a paused thread. A running thread with no
/// earlier bitmap needs no refusal, because the call copies the shadow with
/// the bit to the new bitmap.
///
/// Facts: `lv1.interrupt.raise_function.3`, `lv1.interrupt.raise_function.4`, `lv1.interrupt.configure_irq_state_bitmap.5`, `lv1.interrupt.configure_irq_state_bitmap.7`.
pub(super) fn bitmap_registration(
    request: &HypercallRequest,
    input: &HandlerInput<'_>,
) -> Option<HypercallDisposition> {
    let interrupt = input.groups.interrupt();
    let (bitmaps, ports, paused) = (interrupt.bitmaps(), interrupt.ports(), interrupt.paused());
    refused(request, input, BEFORE_REGISTRATION, |object| {
        !ports.is_pending(object.id)
            && thread_of(request, object).is_some_and(|key| {
                bitmaps.bitmap(key).is_some() || paused.thread(key.thread).is_some()
            })
    })
}

/// The refusal of hypercall 17 while an event on the plug's object is due.
///
/// lv1 gives no second event to an object with a pending event, so such an
/// object needs no refusal.
pub(super) fn disconnect(
    request: &HypercallRequest,
    input: &HandlerInput<'_>,
) -> Option<HypercallDisposition> {
    let ports = input.groups.interrupt().ports();
    refused(request, input, BEFORE_DISCONNECT, |object| {
        on_plug(request, object) && !ports.is_pending(object.id)
    })
}

/// The refusal of hypercall 30 while an event on the plug's object is due.
///
/// lv1 drops an event on an object with a pending event. After the call, the
/// node list of an irq outlet gives the event again, because the source of the
/// event still requests it. A port has no node, so CellGov would give an event
/// that lv1 dropped.
///
/// Facts: `topic:lv1.interrupt.node_list_of_a_port`.
pub(super) fn end_of_interrupt(
    request: &HypercallRequest,
    input: &HandlerInput<'_>,
) -> Option<HypercallDisposition> {
    let ports = input.groups.interrupt().ports();
    refused(request, input, BEFORE_END, |object| {
        let drops = ports.is_pending(object.id) && ports.outlet(object.id).is_some();
        on_plug(request, object) && !drops
    })
}

/// The refusal of hypercall 31 for a paused thread while an event on one of
/// the thread's plugs is due.
pub(super) fn mask_update(
    request: &HypercallRequest,
    input: &HandlerInput<'_>,
) -> Option<HypercallDisposition> {
    let interrupt = input.groups.interrupt();
    let ports = interrupt.ports();
    refused(request, input, BEFORE_MASK_UPDATE, |object| {
        thread_of(request, object).is_some_and(|key| {
            request.thread.is_some_and(|caller| caller != key.thread)
                && interrupt.paused().thread(key.thread).is_some()
        }) && !ports.is_pending(object.id)
    })
}

#[cfg(test)]
#[path = "tests/held_back_tests.rs"]
mod tests;
