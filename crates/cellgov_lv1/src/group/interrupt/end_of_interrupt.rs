//! Hypercall 30, `end_of_interrupt_ext`: the call ends the interrupt of
//! the port or irq outlet on a plug of a logical PPE thread.
//!
//! lv1 clears the object's pending byte and the plug's bit in the
//! thread's status shadow. It then runs the object's node list; see
//! [`cellgov_ps3_abi::lv1::end_of_interrupt`]. These nodes give events:
//! - the node of the virtual UART's outlet gives that outlet an event,
//!   while the UART's shadow holds a bit;
//! - the node of a device interrupt's outlet, or of the audio device's outlet,
//!   gives that outlet an event, while the device's request line is high;
//! - the node of a GPU context's outlet gives an event to the outlet of
//!   each context that has an unmasked interrupt cause;
//! - the node of a type 0 SPE's outlet gives that outlet an event, while
//!   the physical SPU's status register of its class holds a bit of the
//!   class's mask;
//! - the node of a type 1 SPE's outlet gives that outlet an event, while
//!   the kept status of its class holds a bit of the class's mask.
//!
//! The handler reads [`HypercallRequest::thread`] for those events, as
//! lv1's raise does before its interprocessor interrupt.

use cellgov_mem::{GuestMemory, Line};
use cellgov_ps3_abi::lv1::call::END_OF_INTERRUPT_EXT;
use cellgov_ps3_abi::lv1::end_of_interrupt::{
    end_of_interrupt_handler, END_OF_INTERRUPT_NOT_PENDING_R3, END_OF_INTERRUPT_PLUG_R3,
    END_OF_INTERRUPT_PPE_ID_R3, END_OF_INTERRUPT_THREAD_R3, END_OF_INTERRUPT_WRONG_STATE_R3,
};
use cellgov_ps3_abi::lv1::interrupt::THREADS_PER_LOGICAL_PPE;
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::bitmap::IrqStateBitmapKey;
use super::{raise, InterruptChange, InterruptGroupState};
use crate::answer::{
    unmodelled, HypercallAnswer, HypercallDisposition, HypercallRefusal, UnmodelledError,
};
use crate::device_line::{DeviceLines, GPU_AUDIO_INTERRUPT};
use crate::group::gpu::display_event::{outlets_with_a_cause, signal};
use crate::group::gpu::{audio_outlet, GpuState};
use crate::group::hypercall::Hypercall;
use crate::group::spe::physical_interrupt::type_0_spe_node_raise;
use crate::group::spe::segment_interrupt::type_1_spe_node_raise;
use crate::group::spe::SpeState;
use crate::group::uart::{UartState, UART_SHADOW_DOUBLEWORDS};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: END_OF_INTERRUPT_EXT,
    name: "end_of_interrupt_ext",
    cost: None,
    handler: |request, input| {
        end_of_interrupt(
            request,
            input.firmware,
            &EndState {
                spe: input.groups.spe(),
                interrupt: input.groups.interrupt(),
                uart: input.groups.uart(),
                gpu: input.groups.gpu(),
                storage: input.storage,
                lines: input.lines,
            },
        )
    },
}];

/// The state that the hypervisor holds for an end of interrupt.
pub(crate) struct EndState<'a> {
    /// The logical SPEs, with their interrupt masks, the physical SPU of
    /// each type 0 SPE and the interrupt status of a type 1 SPE.
    pub spe: &'a SpeState,
    /// The bitmaps, the shadows, the ports, the irq outlets and the
    /// paused threads.
    pub interrupt: &'a InterruptGroupState,
    /// The virtual UART's outlet and its shadow.
    pub uart: &'a UartState,
    /// The GPU's outlets, and the contexts with their interrupt causes.
    pub gpu: &'a GpuState,
    /// The caller's real address space. It holds the bitmaps, the device
    /// register files, the status registers of the physical SPUs and the
    /// driver info blocks of the GPU contexts.
    pub storage: &'a GuestMemory,
    /// The device interrupt id of each routed register file line.
    pub lines: &'a DeviceLines,
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what: unmodelled(what),
    })
}

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 30: ends the interrupt on plug r5 of thread r4 of the logical PPE r3.
///
/// A call that fails one of lv1's checks gets lv1's own r3, with r4 to
/// r10 cleared:
/// - r3 is not the partition's logical PPE: [`END_OF_INTERRUPT_PPE_ID_R3`];
/// - r4 names no thread: [`END_OF_INTERRUPT_THREAD_R3`];
/// - r5 is above 0xFF: [`END_OF_INTERRUPT_PLUG_R3`];
/// - the plug holds no port or irq outlet:
///   [`END_OF_INTERRUPT_WRONG_STATE_R3`];
/// - the object holds no pending event: [`END_OF_INTERRUPT_NOT_PENDING_R3`].
///
/// Otherwise the answer is r3 = 0 with r4 to r10 cleared. It carries
/// these changes in lv1's order:
/// - the cleared pending event;
/// - lv1's clear of the plug's bit; see [`raise::clear`];
/// - each event that the outlet's node list gives; see [`raise::event`].
///   An event reads the state after the clear and the earlier events.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives the logical PPE id for `firmware`;
/// - the plug holds a device interrupt's outlet, and the request line of
///   the device is unknown, or the run routes no line to the interrupt;
/// - the plug holds a GPU context's outlet, and a device owns a byte of a
///   driver info block that lv1 reads;
/// - the plug holds the second irq outlet of the GPU open, whose node sets a
///   bit in a GPU register that CellGov does not model;
/// - the plug holds the outlet of an enabled type 0 SPE whose class has a
///   mask, and CellGov does not hold the status register of the physical SPU;
/// - the plug holds an irq outlet of a logical SPE of another type than 0
///   and 1, whose node list CellGov does not model;
/// - the clear or an event is a refusal.
pub(crate) fn end_of_interrupt(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &EndState<'_>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| end_of_interrupt_handler(fw).is_some()) else {
        return refuse(
            request,
            "an end of interrupt at a firmware whose lv1 handler is not read",
        );
    };
    let Some(logical_ppe_id) = game_os_logical_ppe_id(firmware) else {
        return refuse(
            request,
            "an end of interrupt at a firmware with an unknown logical PPE id",
        );
    };
    if request.r(3) != logical_ppe_id {
        return lv1_answer(END_OF_INTERRUPT_PPE_ID_R3);
    }
    let Some(thread) = u8::try_from(request.r(4))
        .ok()
        .filter(|&t| u64::from(t) < THREADS_PER_LOGICAL_PPE)
    else {
        return lv1_answer(END_OF_INTERRUPT_THREAD_R3);
    };
    let Ok(plug) = u8::try_from(request.r(5)) else {
        return lv1_answer(END_OF_INTERRUPT_PLUG_R3);
    };
    let key = IrqStateBitmapKey {
        ppe_id: logical_ppe_id,
        thread,
    };
    let ports = state.interrupt.ports();
    let Some(id) = ports.port_on_plug(key, plug).map(|port| port.id) else {
        return lv1_answer(END_OF_INTERRUPT_WRONG_STATE_R3);
    };
    if !ports.is_pending(id) {
        return lv1_answer(END_OF_INTERRUPT_NOT_PENDING_R3);
    }
    let raised = match node_list_raises(state, firmware, id) {
        Ok(raised) => raised,
        Err(error) => return error.refusal(request),
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(InterruptChange::EventCleared(id));
    let bitmaps = state.interrupt.bitmaps();
    if let Err(error) = raise::clear(request, bitmaps, state.storage, key, plug, &mut answer) {
        return error.refusal(request);
    }
    let events = signal(
        &raised,
        request.into(),
        state.interrupt,
        state.storage,
        &mut answer,
    );
    if let Err((_, error)) = events {
        return error.refusal(request);
    }
    HypercallDisposition::Answered(answer)
}

/// The irq outlets that the node list of the port or irq outlet `id` gives
/// an event, in lv1's order.
///
/// - A port from `construct_event_receive_port` has an empty list.
/// - The UART outlet gets an event while any bit in the UART shadow is set
///   [OFW-4.93 lv1 a:0x2F11D0-0x2F11E0].
/// - A device outlet follows [`io_irq_node_raise`].
/// - The outlet of a GPU context follows [`outlets_with_a_cause`].
/// - The outlet of the audio device follows [`io_irq_node_raise`]. Its node
///   ends lv1's mask of the audio interrupt, and a high line then interrupts
///   lv1 again [OFW-4.93 lv1 a:0x219820-0x21983C].
/// - The outlet of a type 0 SPE follows [`type_0_spe_node_raise`].
/// - The outlet of a type 1 SPE follows [`type_1_spe_node_raise`].
///
/// # Errors
///
/// Returns the case of the refusal when:
/// - CellGov does not model the node;
/// - [`io_irq_node_raise`] cannot resolve the device line;
/// - [`type_0_spe_node_raise`] cannot read the status register;
/// - [`outlets_with_a_cause`] cannot read a word.
///
/// Facts: `topic:lv1.interrupt.node_list_of_a_port`, `topic:lv1.gpu.outlet_node`.
fn node_list_raises(
    state: &EndState<'_>,
    firmware: &str,
    id: u64,
) -> Result<Vec<u64>, UnmodelledError> {
    if state.interrupt.ports().port(id).is_some() {
        return Ok(Vec::new());
    }
    let again = |raises: bool| if raises { vec![id] } else { Vec::new() };
    let uart_outlet = state.uart.irq().map(|irq| irq.outlet);
    if uart_outlet == Some(id) {
        return Ok(again(state.uart.shadow() != [0; UART_SHADOW_DOUBLEWORDS]));
    }
    if let Some(interrupt) = state.interrupt.bindings().interrupt_of(id) {
        return io_irq_node_raise(state, interrupt).map(again);
    }
    let mut contexts = state.gpu.context_outlets().values();
    if contexts.any(|&outlet| outlet == id) {
        let masks = state.interrupt.bitmaps().mask_history();
        return outlets_with_a_cause(state.gpu, state.storage, masks);
    }
    let open = state.gpu.open_outlets();
    if audio_outlet(state.gpu) == Some(id) {
        return io_irq_node_raise(state, GPU_AUDIO_INTERRUPT).map(again);
    }
    if open.is_some_and(|outlets| outlets.contains(&id)) {
        return Err(UnmodelledError::new(
            "an end of interrupt on an irq outlet of the GPU open, whose node sets a bit of \
             unknown effect in GPU register 0x88008",
        ));
    }
    if let Some(raises) = type_1_spe_node_raise(state.spe, firmware, id) {
        return Ok(again(raises));
    }
    if let Some(raises) = type_0_spe_node_raise(state.spe, firmware, state.storage, id) {
        return raises.map(again).map_err(UnmodelledError::new);
    }
    Err(UnmodelledError::new(
        "an end of interrupt on an irq outlet of a logical SPE, whose node list lv1 runs",
    ))
}

/// Checks whether the request line for `interrupt` gives its outlet another event.
///
/// The runtime must route the interrupt to a register file with a known request line.
/// A high line gives another event. A low line gives none.
///
/// # Errors
///
/// Returns the case of the refusal if the route is absent or the line is unknown.
///
/// Facts: `topic:lv1.interrupt.a_device_interrupt_s_node`.
fn io_irq_node_raise(state: &EndState<'_>, interrupt: u64) -> Result<bool, UnmodelledError> {
    match state.lines.line_of(interrupt, state.storage) {
        Some(Line::High) => Ok(true),
        Some(Line::Low) => Ok(false),
        Some(Line::Unknown) => Err(UnmodelledError::new(
            "an end of interrupt on an irq outlet whose device's request line is unknown",
        )),
        None => Err(UnmodelledError::new(
            "an end of interrupt on an irq outlet whose device line the run does not route",
        )),
    }
}

#[cfg(test)]
#[path = "tests/end_of_interrupt_tests.rs"]
mod tests;
