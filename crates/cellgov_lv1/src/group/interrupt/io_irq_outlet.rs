//! Hypercalls 120 and 121 construct and destroy the irq outlet of a
//! device interrupt:
//! - `construct_io_irq_outlet` (120) gives a device interrupt an irq
//!   outlet of the calling partition;
//! - `destruct_io_irq_outlet` (121) removes the outlet's binding and its
//!   plug connection, and destroys it.
//!
//! The hypervisor keeps the outlet with the other irq outlets, and keeps
//! each binding of an interrupt id to its outlet. A device interrupt
//! reaches the outlet through that binding. lv1 frees the id of a
//! destroyed outlet at a time that CellGov does not know, so the
//! hypervisor keeps that id as released.
//!
//! lv1 takes the outlet's id from the partition's object table; see
//! [`cellgov_ps3_abi::lv1::io_irq_outlet`]. A console capture gives the
//! id of each call of the GameOS kernel's boot, by the call's `sc`
//! address and its interrupt id. So the handler reads
//! [`HypercallRequest::pc`], although lv1 does not read it.

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::{CONSTRUCT_IO_IRQ_OUTLET, DESTRUCT_IO_IRQ_OUTLET};
use cellgov_ps3_abi::lv1::io_irq_outlet::{
    game_os_io_irq_outlet_id, io_irq_outlet_handler, IO_IRQ_INTERRUPT_ID_MAX,
    IO_IRQ_OUTLET_DESTRUCT_NO_ENTRY_R3, IO_IRQ_OUTLET_ID_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::event_port::EventReceivePort;
use super::irq_plug::PlugState;
use super::object_table::{CapturedIdRefusal, ObjectTable};
use super::raise;
use super::{InterruptChange, IO_IRQ_BINDING_SOURCE};
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[
    Hypercall {
        number: CONSTRUCT_IO_IRQ_OUTLET,
        name: "construct_io_irq_outlet",
        cost: None,
        handler: |request, input| {
            let interrupt = input.groups.interrupt();
            let table = ObjectTable {
                ports: interrupt.ports(),
                spes: input.groups.spe().spes(),
                spaces: input.groups.memory().spaces(),
            };
            construct_and_bind(request, input.firmware, table, interrupt.bindings())
        },
    },
    Hypercall {
        number: DESTRUCT_IO_IRQ_OUTLET,
        name: "destruct_io_irq_outlet",
        cost: None,
        handler: |request, input| {
            let bindings = input.groups.interrupt().bindings();
            let uart = input.groups.uart().irq().map(|irq| irq.outlet);
            let gpu = input.groups.gpu();
            let open = gpu.open_outlets().into_iter().flatten();
            let contexts = gpu.context_outlets().values().copied();
            let other_outlets: Vec<u64> = uart.into_iter().chain(open).chain(contexts).collect();
            destruct_outlet(
                request,
                input.firmware,
                &PlugState::of(input),
                bindings,
                &other_outlets,
            )
        },
    },
];

/// The binding of one device interrupt id to the irq outlet that
/// hypercall 120 constructed for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IoIrqBinding {
    /// The device interrupt id, r3 of the call.
    pub interrupt: u64,
    /// The id of the outlet.
    pub outlet: u64,
}

/// Field 1 is the interrupt id, and field 2 is the outlet id.
impl LaneValue for IoIrqBinding {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.interrupt);
        lanes.lane(2, 0, self.outlet);
    }
}

/// Stores at most one irq outlet per device interrupt id.
///
/// Facts: `hcall:construct_io_irq_outlet`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IoIrqBindingState {
    outlets: BTreeMap<u64, u64>,
}

impl IoIrqBindingState {
    /// The id of the outlet bound to the interrupt id `interrupt`, or
    /// `None` when no call bound one.
    pub fn outlet(&self, interrupt: u64) -> Option<u64> {
        self.outlets.get(&interrupt).copied()
    }

    /// The outlet id of each bound interrupt id, by interrupt id.
    pub fn outlets(&self) -> &BTreeMap<u64, u64> {
        &self.outlets
    }

    /// The interrupt id that the outlet with the id `outlet` is bound to,
    /// or `None` when no binding names that outlet.
    pub fn interrupt_of(&self, outlet: u64) -> Option<u64> {
        self.outlets
            .iter()
            .find(|&(_, &bound)| bound == outlet)
            .map(|(&interrupt, _)| interrupt)
    }

    pub(crate) fn bind(&mut self, binding: IoIrqBinding) {
        let earlier = self.outlets.insert(binding.interrupt, binding.outlet);
        debug_assert!(earlier.is_none(), "a second binding for {binding:?}");
    }

    pub(crate) fn unbind(&mut self, binding: IoIrqBinding) {
        let earlier = self.outlets.remove(&binding.interrupt);
        debug_assert_eq!(earlier, Some(binding.outlet), "an unbind of {binding:?}");
    }

    /// The sync-state term of the bindings: one object of
    /// `IO_IRQ_BINDING_SOURCE` per binding, keyed by its index in
    /// interrupt id order. A state with no binding adds no term.
    pub fn sync_term(&self) -> u128 {
        (0u64..)
            .zip(&self.outlets)
            .fold(0u128, |sum, (index, (&interrupt, &outlet))| {
                sum.wrapping_add(lanes::value_term(
                    IO_IRQ_BINDING_SOURCE,
                    index,
                    &IoIrqBinding { interrupt, outlet },
                ))
            })
    }
}

/// Hypercall 120 as [`construct_outlet`] answers it, with the binding of
/// the new outlet to the interrupt id r3.
///
/// The call is a refusal when `bindings` already binds an outlet to r3.
/// Every partition shares lv1's io irq table, and the bind also depends
/// on words that CellGov does not hold.
///
/// A failed lv1 bind returns
/// [`cellgov_ps3_abi::lv1::io_irq_outlet::IO_IRQ_OUTLET_BUSY_R3`] and
/// keeps the new outlet's object id. No object of the hypervisor holds
/// that id, and it changes the ids of later objects.
///
/// Facts: `hcall:construct_io_irq_outlet`.
pub(crate) fn construct_and_bind(
    request: &HypercallRequest,
    firmware: Option<&str>,
    table: ObjectTable<'_>,
    bindings: &IoIrqBindingState,
) -> HypercallDisposition {
    let interrupt = request.r(3);
    if bindings.outlet(interrupt).is_some() {
        return refuse(
            request,
            "an io irq outlet call for an interrupt id that an outlet is already bound to",
        );
    }
    let mut disposition = construct_outlet(request, firmware, table);
    if let HypercallDisposition::Answered(answer) = &mut disposition {
        let constructed = answer.changes.iter().find_map(|change| match change {
            crate::group::state::StateChange::Interrupt(change) => match **change {
                InterruptChange::OutletConstructed(outlet) => Some(outlet.id),
                _ => None,
            },
            _ => None,
        });
        if let Some(outlet) = constructed {
            answer.push_change(InterruptChange::OutletBound(IoIrqBinding {
                interrupt,
                outlet,
            }));
        }
    }
    disposition
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what: unmodelled(what),
    })
}

/// Hypercall 120: an irq outlet for the device interrupt r3.
///
/// An interrupt id above [`IO_IRQ_INTERRUPT_ID_MAX`] gets lv1's own r3,
/// [`IO_IRQ_OUTLET_ID_R3`], with r4 to r10 cleared. For a call that a
/// console capture gives, the answer is r3 = 0, the outlet id in r4 and
/// r5 to r10 cleared. The answer carries the new outlet.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives the outlet id for the call's address and interrupt
///   id at `firmware`;
/// - the hypervisor already holds a port, an irq outlet, a logical SPE or an
///   address space with that id;
/// - an object id below that id is free, so lv1 would give the call that
///   lower id; see [`ObjectTable::check_captured`];
/// - a destruct call released that id or a lower id.
pub(crate) fn construct_outlet(
    request: &HypercallRequest,
    firmware: Option<&str>,
    table: ObjectTable<'_>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| io_irq_outlet_handler(fw).is_some()) else {
        return refuse(
            request,
            "an io irq outlet call at a firmware whose lv1 handler is not read",
        );
    };
    let interrupt = request.r(3);
    if interrupt > IO_IRQ_INTERRUPT_ID_MAX {
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
            IO_IRQ_OUTLET_ID_R3,
            [],
        ));
    }
    let no_source =
        "an io irq outlet call with an unknown outlet id for its address and interrupt id";
    let Some(id) = game_os_io_irq_outlet_id(firmware, request.pc, interrupt) else {
        return refuse(request, no_source);
    };
    match table.check_captured(firmware, id) {
        Ok(()) => {}
        Err(CapturedIdRefusal::NoHeldIdSource) => return refuse(request, no_source),
        Err(CapturedIdRefusal::Held) => {
            return refuse(
                request,
                "an io irq outlet call whose outlet id the hypervisor already holds",
            )
        }
        Err(CapturedIdRefusal::LowerFree) => return refuse(
            request,
            "an io irq outlet call while a lower object id is free, so lv1 would give it that id",
        ),
        Err(CapturedIdRefusal::Released) => return refuse(
            request,
            "an io irq outlet call at or above a released object id, which lv1 frees at an unknown time",
        ),
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [id]);
    answer.push_change(InterruptChange::OutletConstructed(EventReceivePort::new(
        id,
    )));
    HypercallDisposition::Answered(answer)
}

/// Hypercall 121: destroys the irq outlet r3 that hypercall 120 constructed.
///
/// The answer clears r4 to r10. It carries these changes, in lv1's order:
/// - the removal of the outlet's binding to its interrupt id;
/// - for a connected outlet, lv1's clear of the plug's bit; see
///   [`raise::clear`];
/// - the removal of the outlet, whose id the hypervisor keeps as released.
///
/// The answer carries no change for the two words that lv1's unbind writes
/// in its io irq table and in the window of the BE's I/O interface 1. The
/// hypervisor models neither lv1's heap nor a register of that window. The
/// binding and the plug's bit hold the routing that those words record.
///
/// See [`cellgov_ps3_abi::lv1::io_irq_outlet`] for lv1's steps. r3 gets
/// [`IO_IRQ_OUTLET_DESTRUCT_NO_ENTRY_R3`], with r4 to r10 cleared, when r3
/// names one of these:
/// - an event receive port;
/// - a logical SPE or an address space;
/// - the irq outlet of the virtual UART;
/// - an irq outlet of the GPU open or of a GPU context;
/// - an irq outlet of a logical SPE;
/// - a released id.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - no storage holds the status doubleword of the plug.
///
/// `other_outlets` holds the irq outlets of the virtual UART and of the GPU,
/// which r3 can name too.
///
/// Facts: `hcall:destruct_io_irq_outlet`, `topic:lv1.uart.irq_outlet`,
/// `topic:lv1.interrupt.objects_that_fail_the_destruct_checks`.
pub(crate) fn destruct_outlet(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &PlugState<'_>,
    bindings: &IoIrqBindingState,
    other_outlets: &[u64],
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| io_irq_outlet_handler(fw).is_some()) else {
        return refuse(
            request,
            "an io irq outlet destruct at a firmware whose lv1 handler is not read",
        );
    };
    let id = request.r(3);
    // Each outlet of a logical SPE fails the handler's check of +136.
    let spe_outlet = state.spes.owns_outlet(firmware, id);
    // The outlets of the virtual UART and of the GPU fail the same check.
    if state.ports.port(id).is_some()
        || state.spes.spe(id).is_some()
        || state.spaces.space(id).is_some()
        || state.ports.is_released(id)
        || other_outlets.contains(&id)
        || spe_outlet
    {
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
            IO_IRQ_OUTLET_DESTRUCT_NO_ENTRY_R3,
            [],
        ));
    }
    let Some(&outlet) = state.ports.outlet(id) else {
        return refuse(
            request,
            "an io irq outlet destruct whose outlet id names no object CellGov holds",
        );
    };
    let Some(interrupt) = bindings.interrupt_of(id) else {
        return refuse(
            request,
            "an io irq outlet destruct of an outlet that construct_io_irq_outlet did not construct",
        );
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(InterruptChange::OutletUnbound(IoIrqBinding {
        interrupt,
        outlet: id,
    }));
    if let Some(key) = outlet.connection {
        if let Err(error) = raise::clear(
            request,
            state.bitmaps,
            state.storage,
            key,
            outlet.plug,
            &mut answer,
        ) {
            return error.refusal(request);
        }
    }
    answer.push_change(InterruptChange::OutletDestructed(id));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/io_irq_outlet_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/io_irq_outlet_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/io_irq_outlet_lower_id_tests.rs"]
mod lower_id_tests;

#[cfg(test)]
#[path = "tests/io_irq_outlet_bind_tests.rs"]
mod bind_tests;

#[cfg(test)]
#[path = "tests/io_irq_outlet_dispatch_tests.rs"]
mod dispatch_tests;

#[cfg(test)]
#[path = "tests/io_irq_outlet_destruct_tests.rs"]
mod destruct_tests;
