//! Hypercalls 12 and 17 connect an event receive port or an irq outlet to
//! a plug of a logical PPE thread, and disconnect it:
//! - `connect_irq_plug_ext` (12) connects the port that r6 names;
//! - `disconnect_irq_plug_ext` (17) disconnects the port on the plug.
//!
//! r3 and r4 name the thread. lv1 does not compare r4 with the calling
//! thread in its argument checks. Only a connect of a port or an outlet
//! with a pending event reads [`HypercallRequest::thread`], for the raise
//! of the plug's bit; see [`raise::raise`]. The hypervisor keeps the
//! connection in the port or the outlet; see [`EventReceivePort`].
//!
//! lv1 constructs an outlet with the port constructor, so an outlet
//! passes each check that a port passes; see [`cellgov_ps3_abi::lv1::spe`].

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::{CONNECT_IRQ_PLUG_EXT, DISCONNECT_IRQ_PLUG_EXT};
use cellgov_ps3_abi::lv1::interrupt::THREADS_PER_LOGICAL_PPE;
use cellgov_ps3_abi::lv1::irq_plug::{
    irq_plug_handler, IRQ_PLUGS_PER_THREAD, IRQ_PLUG_FREE_R3, IRQ_PLUG_IN_USE_R3, IRQ_PLUG_PLUG_R3,
    IRQ_PLUG_PORT_CONNECTED_R3, IRQ_PLUG_PORT_R3, IRQ_PLUG_PPE_ID_R3, IRQ_PLUG_R7_R3,
    IRQ_PLUG_THREAD_R3,
};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::bitmap::{IrqStateBitmapKey, IrqStateBitmapState};
use super::event_port::{EventReceivePort, EventReceivePortState};
use super::pause::PausedThreadState;
use super::raise::{self, RaiseState};
use super::{held_back, InterruptChange};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::{HandlerInput, Hypercall};
use crate::group::memory::address_space::AddressSpaceState;
use crate::group::spe::LogicalSpeState;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[
    Hypercall {
        number: CONNECT_IRQ_PLUG_EXT,
        name: "connect_irq_plug_ext",
        cost: None,
        handler: |request, input| {
            connect_plug(
                request,
                input.firmware,
                &PlugState::of(input),
                input.groups.interrupt().paused(),
            )
        },
    },
    Hypercall {
        number: DISCONNECT_IRQ_PLUG_EXT,
        name: "disconnect_irq_plug_ext",
        cost: None,
        handler: |request, input| {
            held_back::disconnect(request, input)
                .unwrap_or_else(|| disconnect_plug(request, input.firmware, &PlugState::of(input)))
        },
    },
];

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// The state that the hypervisor holds for a plug step or an outlet destruct.
pub(crate) struct PlugState<'a> {
    /// The virtual address spaces, whose ids name objects of another
    /// class.
    pub spaces: &'a AddressSpaceState,
    /// The logical SPEs, whose ids name objects of another class.
    pub spes: &'a LogicalSpeState,
    /// The interrupt state bitmaps.
    pub bitmaps: &'a IrqStateBitmapState,
    /// The event receive ports and the irq outlets.
    pub ports: &'a EventReceivePortState,
    /// The caller's real address space, which holds the bitmaps.
    pub storage: &'a GuestMemory,
}

impl<'a> PlugState<'a> {
    /// The state of a plug step from the handler input `input`.
    pub(crate) fn of(input: &HandlerInput<'a>) -> Self {
        let interrupt = input.groups.interrupt();
        PlugState {
            spaces: input.groups.memory().spaces(),
            spes: input.groups.spe().spes(),
            bitmaps: interrupt.bitmaps(),
            ports: interrupt.ports(),
            storage: input.storage,
        }
    }
}

/// Hypercall 12: connects the port or irq outlet r6 to plug r5 of thread r4 of the logical PPE r3.
///
/// The answer clears r4 to r10. It carries the port or the outlet with
/// its connection and its plug, and the hypervisor keeps it. It also
/// carries one of these steps on the plug's bit:
/// - for a port or an outlet with a pending event, lv1's raise; see
///   [`raise::raise`];
/// - for any other port or outlet, lv1's clear; see [`raise::clear`].
///
/// The raise leaves the pending event set.
///
/// A call that fails one of lv1's checks gets lv1's own r3, with r4 to
/// r10 cleared. See [`IRQ_PLUG_PPE_ID_R3`] for the checks and their
/// order. A plug that holds another port or outlet leaves the new plug in
/// the port or the outlet without a connection, as lv1 does.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives the logical PPE id for `firmware`;
/// - r6 names no object that CellGov holds;
/// - the step on the plug's bit is a refusal of [`raise::raise`] or
///   [`raise::clear`].
///
/// Facts: `hcall:connect_irq_plug_ext`, `topic:lv1.interrupt.connect_step`.
pub(crate) fn connect_plug(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &PlugState<'_>,
    paused: &PausedThreadState,
) -> HypercallDisposition {
    let PlugArgs {
        logical_ppe_id,
        key,
        plug,
    } = match plug_args(request, firmware) {
        Ok(args) => args,
        Err(failure) => return failure.answer(request),
    };
    let port_id = request.r(6);
    if request.r(7) != 0 {
        return lv1_answer(IRQ_PLUG_R7_R3);
    }
    let (port, change): (EventReceivePort, fn(EventReceivePort) -> InterruptChange) =
        if let Some(port) = state.ports.port(port_id) {
            (*port, InterruptChange::PlugConnect)
        } else if let Some(outlet) = state.ports.outlet(port_id) {
            (*outlet, InterruptChange::OutletPlugConnect)
        } else if port_id == logical_ppe_id
            || state.spaces.space(port_id).is_some()
            || state.spes.spe(port_id).is_some()
        {
            return lv1_answer(IRQ_PLUG_PORT_R3);
        } else {
            return refuse(
                request,
                "an IRQ plug call whose port id names no object CellGov holds",
            );
        };
    if port.connection.is_some() {
        return lv1_answer(IRQ_PLUG_PORT_CONNECTED_R3);
    }
    if state.ports.port_on_plug(key, plug).is_some() {
        let mut answer = HypercallAnswer::lv1_status(IRQ_PLUG_IN_USE_R3, []);
        answer.push_change(change(EventReceivePort { plug, ..port }));
        return HypercallDisposition::Answered(answer);
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    let bit = if state.ports.is_pending(port.id) {
        let raise_state = RaiseState {
            bitmaps: state.bitmaps,
            ports: state.ports,
            paused,
            storage: state.storage,
        };
        raise::raise(request.into(), &raise_state, key, plug, &mut answer)
    } else {
        raise::clear(
            request,
            state.bitmaps,
            state.storage,
            key,
            plug,
            &mut answer,
        )
    };
    if let Err(error) = bit {
        return error.refusal(request);
    }
    answer.push_change(change(EventReceivePort {
        connection: Some(key),
        plug,
        ..port
    }));
    HypercallDisposition::Answered(answer)
}

/// The arguments of a plug call that pass lv1's checks of r3, r4 and r5.
struct PlugArgs {
    /// The logical PPE id of the firmware.
    logical_ppe_id: u64,
    /// The thread that r3 and r4 name.
    key: IrqStateBitmapKey,
    /// The plug in r5.
    plug: u8,
}

/// A plug call that fails the checks of [`plug_args`].
enum PlugArgsFailure {
    /// CellGov refuses the call with this text.
    Refused(&'static str),
    /// lv1 answers with this r3, and r4 to r10 cleared.
    Lv1(u64),
}

impl PlugArgsFailure {
    /// The answer to `request`.
    fn answer(self, request: &HypercallRequest) -> HypercallDisposition {
        match self {
            Self::Refused(what) => refuse(request, what),
            Self::Lv1(r3) => lv1_answer(r3),
        }
    }
}

/// The checks of r3, r4 and r5 that hypercalls 12 and 17 make first, in
/// this order.
///
/// # Errors
///
/// Returns the failure that gives the answer to the call in these cases:
/// - a refusal when no lv1 image read shows the handlers for `firmware`,
///   or no source gives its logical PPE id;
/// - lv1's own r3 for the first argument that fails its check.
fn plug_args(
    request: &HypercallRequest,
    firmware: Option<&str>,
) -> Result<PlugArgs, PlugArgsFailure> {
    let Some(firmware) = firmware.filter(|fw| irq_plug_handler(fw).is_some()) else {
        return Err(PlugArgsFailure::Refused(
            "an IRQ plug call at a firmware whose lv1 handler is not read",
        ));
    };
    let Some(logical_ppe_id) = game_os_logical_ppe_id(firmware) else {
        return Err(PlugArgsFailure::Refused(
            "an IRQ plug call at a firmware whose logical PPE id no source gives",
        ));
    };
    let (ppe_id, thread, plug) = (request.r(3), request.r(4), request.r(5));
    if ppe_id != logical_ppe_id {
        return Err(PlugArgsFailure::Lv1(IRQ_PLUG_PPE_ID_R3));
    }
    let Some(thread) = u8::try_from(thread)
        .ok()
        .filter(|&t| u64::from(t) < THREADS_PER_LOGICAL_PPE)
    else {
        return Err(PlugArgsFailure::Lv1(IRQ_PLUG_THREAD_R3));
    };
    let Some(plug) = u8::try_from(plug)
        .ok()
        .filter(|&p| u64::from(p) < IRQ_PLUGS_PER_THREAD)
    else {
        return Err(PlugArgsFailure::Lv1(IRQ_PLUG_PLUG_R3));
    };
    Ok(PlugArgs {
        logical_ppe_id,
        key: IrqStateBitmapKey { ppe_id, thread },
        plug,
    })
}

/// Hypercall 17: disconnects the port or irq outlet on plug r5.
///
/// Thread r4 of the logical PPE r3 holds the plug. The answer clears r4 to r10. It carries lv1's clear of the plug's bit,
/// and the port or the outlet with no connection; see [`raise::clear`].
/// The port keeps its plug, as lv1 keeps +144 of the port.
///
/// A call that fails one of lv1's checks gets lv1's own r3, with r4 to
/// r10 cleared. A plug that holds no port or outlet gets
/// [`IRQ_PLUG_FREE_R3`]. See [`cellgov_ps3_abi::lv1::irq_plug`] for the
/// checks and their order.
///
/// The registered handler also refuses some calls while an event is due; see
/// [`held_back::disconnect`]. This function is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives the logical PPE id for `firmware`;
/// - no storage holds the status doubleword of the plug.
pub(crate) fn disconnect_plug(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &PlugState<'_>,
) -> HypercallDisposition {
    let PlugArgs { key, plug, .. } = match plug_args(request, firmware) {
        Ok(args) => args,
        Err(failure) => return failure.answer(request),
    };
    let Some(&port) = state.ports.port_on_plug(key, plug) else {
        return lv1_answer(IRQ_PLUG_FREE_R3);
    };
    let change = if state.ports.port(port.id).is_some() {
        InterruptChange::PlugDisconnect
    } else {
        InterruptChange::OutletPlugDisconnect
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    if let Err(error) = raise::clear(
        request,
        state.bitmaps,
        state.storage,
        key,
        plug,
        &mut answer,
    ) {
        return error.refusal(request);
    }
    answer.push_change(change(EventReceivePort {
        connection: None,
        ..port
    }));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/irq_plug_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/irq_plug_disconnect_tests.rs"]
mod disconnect_tests;

#[cfg(test)]
#[path = "tests/irq_plug_state_tests.rs"]
mod state_tests;

#[cfg(test)]
#[path = "tests/console_irq_plug_map_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/irq_plug_outlet_tests.rs"]
mod outlet_tests;

#[cfg(test)]
#[path = "tests/irq_plug_boot_outlet_tests.rs"]
mod boot_outlet_tests;

#[cfg(test)]
#[path = "tests/irq_plug_clear_path_tests.rs"]
mod clear_path_tests;

#[cfg(test)]
#[path = "tests/irq_plug_pending_tests.rs"]
mod pending_tests;

#[cfg(test)]
#[path = "tests/irq_plug_raised_bit_tests.rs"]
mod raised_bit_tests;

#[cfg(test)]
#[path = "tests/irq_plug_spe_id_tests.rs"]
mod spe_id_tests;
