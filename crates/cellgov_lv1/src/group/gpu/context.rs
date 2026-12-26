//! Hypercall 217, `gpu_context_allocate`: lv1 gives the calling partition
//! a GPU context over one of its GPU memory allocations.
//!
//! The handler answers the call at 4.93; see
//! [`cellgov_ps3_abi::lv1::gpu::GPU_CONTEXT_SLOTS`].

use std::collections::BTreeMap;

use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::GPU_CONTEXT_ALLOCATE;
use cellgov_ps3_abi::lv1::device_bus::{io_segment_index, IO_SEGMENT_SIZE_MAX};
use cellgov_ps3_abi::lv1::gpu::{
    gpu_context_allocate_handler, gpu_context_handle, gpu_context_io_page_shift,
    gpu_context_io_window, gpu_memory_handle_slot, GPU_CONTEXT_ALLOCATE_FULL_R3,
    GPU_CONTEXT_ALLOCATE_R3, GPU_CONTEXT_SLOTS, GPU_DMA_CONTROL_BYTES, GPU_DRIVER_INFO_BYTES,
    GPU_REPORTS_BYTES,
};

use super::device::{pause_and_resume_fifo, pause_fifo, resume_fifo};
use super::driver_info::DriverInfo;
use super::open::GpuRegions;
use super::{display_event, outlet, storage, GpuChange, GpuState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::device_bus::IoSegment;
use crate::group::hypercall::{HandlerInput, Hypercall};
use crate::group::state::StateChange;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GPU_CONTEXT_ALLOCATE,
    name: "gpu_context_allocate",
    cost: None,
    handler: |request, input| {
        let allocated = allocate(request, input.firmware, input.groups.gpu());
        with_context_memory(allocated, request, input)
    },
}];

/// The call for a context whose memory allocation the state does not hold.
const NO_MEMORY: UnmodelledError = UnmodelledError::new(
    "a gpu_context_allocate whose memory allocation the hypervisor does not hold",
);

/// `disposition` with the irq outlet of the new context, and with the
/// driver info block and the reports that lv1 writes for it. The first
/// context starts the display events. An answer that makes no context stays
/// as it is.
///
/// The call is a refusal when the state does not hold the context's memory
/// allocation, or when [`outlet::construct_for_context`] fails.
fn with_context_memory(
    mut disposition: HypercallDisposition,
    request: &HypercallRequest,
    input: &HandlerInput<'_>,
) -> HypercallDisposition {
    let HypercallDisposition::Answered(answer) = &mut disposition else {
        return disposition;
    };
    let made = answer.changes.iter().find_map(|change| match change {
        StateChange::Gpu(change) => match **change {
            GpuChange::ContextAllocated { slot, context } => Some((slot, context)),
            _ => None,
        },
        _ => None,
    });
    let Some((slot, context)) = made else {
        return disposition;
    };
    let allocations = input.groups.gpu().memory_allocations();
    let Some(&allocation) = allocations.get(&context.memory_slot) else {
        return NO_MEMORY.refusal(request);
    };
    let outlet = match outlet::construct_for_context(answer, slot, input) {
        Ok(outlet) => outlet,
        Err(missing) => return missing.refusal(request),
    };
    for started in display_event::start(input.groups.gpu(), request.tick) {
        answer.push_change(started);
    }
    let info = DriverInfo {
        slot,
        context,
        allocation,
        outlet,
    };
    storage::with_writes(disposition, Some(&info), request, input.storage)
}

/// The call at a firmware whose handler no lv1 image read shows.
const UNREAD_FIRMWARE: UnmodelledError =
    UnmodelledError::new("a gpu_context_allocate at a firmware whose lv1 handler is not read");

/// A new context while a display event or the end of a flip timer is due.
pub(super) const EVENT_DUE: UnmodelledError = UnmodelledError::new(
    "a gpu_context_allocate that makes a context after the time of a display event or of the end \
     of a flip timer that CellGov did not give yet: lv1 handles that event before the call",
);

/// One context of `gpu_context_allocate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuContext {
    /// The slot of the memory allocation that the context uses.
    pub memory_slot: u32,
    /// The system mode, r4 of the call.
    pub system_mode: u64,
}

/// Field 1 is the slot of the memory allocation, and field 2 the system
/// mode.
impl LaneValue for GpuContext {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.memory_slot));
        lanes.lane(2, 0, self.system_mode);
    }
}

/// The I/O segments that lv1 makes for a new context with the system mode
/// `system_mode` in slot `slot`.
///
/// Facts: `topic:lv1.gpu.context_io_window`.
pub(super) fn io_segments(slot: u32, system_mode: u64) -> impl Iterator<Item = IoSegment> {
    let window = gpu_context_io_window(slot, system_mode);
    let first = io_segment_index(window.address);
    let end = io_segment_index(window.address + window.size);
    (first..end).map(move |index| IoSegment {
        index,
        size: IO_SEGMENT_SIZE_MAX,
        page_shift: gpu_context_io_page_shift(system_mode),
    })
}

/// The first slot that holds no context, or `None` when each slot holds
/// one.
fn free_slot(held: &BTreeMap<u32, GpuContext>) -> Option<u32> {
    (0..GPU_CONTEXT_SLOTS).find(|slot| !held.contains_key(slot))
}

/// r4 to r8 of the answer that gives the context in slot `slot`.
fn outputs(slot: u32, regions: GpuRegions) -> [u64; 5] {
    let unit = u64::from(slot);
    [
        gpu_context_handle(slot),
        regions.register_area + unit * GPU_DMA_CONTROL_BYTES,
        regions.lv1_area + unit * GPU_DRIVER_INFO_BYTES,
        regions.kept_area + unit * GPU_REPORTS_BYTES,
        GPU_REPORTS_BYTES,
    ]
}

/// Allocates a GPU context for the calling partition (hypercall 217).
///
/// On success, r3 is 0, and r4 to r8 hold the outputs that
/// [`GPU_CONTEXT_ALLOCATE`] lists. The answer carries the context. The
/// state then holds the context's I/O segments, and the GPU registers that
/// lv1 writes for the system mode; see [`GpuState::io_segments`] and
/// [`GpuState::mode_registers`].
///
/// These failures clear r4 to r10:
/// - With no GPU open, or a memory handle that names no allocation, r3
///   is [`GPU_CONTEXT_ALLOCATE_R3`].
/// - With a context in each slot, r3 is [`GPU_CONTEXT_ALLOCATE_FULL_R3`].
///
/// With the GPU open, lv1 pauses the FIFO before it checks the call, and
/// resumes it only after a success. A failure then leaves one more pause in
/// the count.
///
/// The model makes these assumptions:
/// - lv1's GPU state word holds 0. A nonzero word needs a `gpu_open` that
///   CellGov refuses.
/// - lv1's allocations of its objects succeed.
///
/// The registered handler adds the parts of [`with_context_memory`].
///
/// # Errors
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the call makes a context, and an event is due; see
///   [`display_event::no_event_is_due`].
///
/// Facts: `hcall:gpu_context_allocate`, `topic:lv1.gpu.context_side_effects`.
pub(crate) fn allocate(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &GpuState,
) -> HypercallDisposition {
    if firmware.and_then(gpu_context_allocate_handler).is_none() {
        return UNREAD_FIRMWARE.refusal(request);
    }
    let Some((device, regions)) = state.device().zip(state.regions()) else {
        let answer = HypercallAnswer::lv1_status(GPU_CONTEXT_ALLOCATE_R3, []);
        return HypercallDisposition::Answered(answer);
    };
    let paused = pause_fifo(device.fifo_pauses);
    let failed = |r3| {
        let mut answer = HypercallAnswer::lv1_status(r3, []);
        answer.push_change(GpuChange::FifoPausesSet(paused));
        HypercallDisposition::Answered(answer)
    };
    let memory_slot = gpu_memory_handle_slot(request.r(3));
    if !state.memory_allocations().contains_key(&memory_slot) {
        return failed(GPU_CONTEXT_ALLOCATE_R3);
    }
    let Some(slot) = free_slot(state.contexts()) else {
        return failed(GPU_CONTEXT_ALLOCATE_FULL_R3);
    };
    if let Err(missing) = display_event::no_event_is_due(state, request.tick, EVENT_DUE) {
        return missing.refusal(request);
    }
    let mut answer = HypercallAnswer::success(outputs(slot, regions));
    answer.push_change(GpuChange::ContextAllocated {
        slot,
        context: GpuContext {
            memory_slot,
            system_mode: request.r(4),
        },
    });
    // The constructor also pauses and resumes the FIFO in pairs, inside the
    // pause of the handler. Each context gets the pair of its channel
    // [OFW-4.93 lv1 a:0x21C280-0x21C2D8]. A later pair keeps the count that
    // the first one leaves, so one pair stands for all of them.
    answer.push_change(GpuChange::FifoPausesSet(resume_fifo(
        pause_and_resume_fifo(paused),
    )));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/context_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/context_console_tests.rs"]
mod console_tests;
