//! Hypercall 120, `construct_io_irq_outlet`: the call gives a device
//! interrupt an irq outlet of the calling partition.
//!
//! lv1 takes the outlet's id from the partition's object table, so the
//! partition's other objects decide it; see
//! [`cellgov_ps3_abi::lv1::io_irq_outlet`]. A console capture gives the
//! id of each call of the GameOS kernel's boot, by the call's `sc`
//! address and its interrupt id. So the handler reads
//! [`HypercallRequest::pc`], although lv1 does not read it.
//!
//! lv1 constructs the outlet with the port constructor's object
//! constructor, and `connect_irq_plug_ext` connects it as it connects an
//! outlet of a logical SPE. So the hypervisor keeps the outlet with the
//! other irq outlets, and hashes it.
//!
//! lv1 binds the outlet to the interrupt id in a table that the id
//! indexes, and a device interrupt reaches the outlet through that table.
//! So the hypervisor keeps each binding, and hashes it.

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::CONSTRUCT_IO_IRQ_OUTLET;
use cellgov_ps3_abi::lv1::io_irq_outlet::{
    game_os_io_irq_outlet_id, io_irq_outlet_handler, GAME_OS_IO_IRQ_OUTLETS,
    IO_IRQ_INTERRUPT_ID_MAX, IO_IRQ_OUTLET_ID_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::event_port::{EventReceivePort, EventReceivePortState};
use super::{InterruptChange, IO_IRQ_BINDING_SOURCE};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::spe::LogicalSpeState;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: CONSTRUCT_IO_IRQ_OUTLET,
    name: "construct_io_irq_outlet",
    cost: None,
    handler: |request, input| {
        let interrupt = input.groups.interrupt();
        construct_and_bind(
            request,
            input.firmware,
            interrupt.ports(),
            interrupt.bindings(),
            input.groups.spe().spes(),
        )
    },
}];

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

/// The irq outlet that hypercall 120 bound to each device interrupt id.
///
/// The handler binds the outlet to the interrupt id
/// [OFW-4.93 lv1 a:0x2C0760-0x2C0778]. lv1's io irq table holds the
/// outlet in its entry at +40 + 24 * id, and the bind fails while that
/// entry holds an outlet whose word at +8, shifted right by 2, is not 0
/// [OFW-4.93 lv1 a:0x2C03F8-0x2C0424]. The console capture
/// [`cellgov_ps3_abi::lv1::io_irq_outlet::IO_IRQ_OUTLET_CAPTURE`] finds 4
/// in that word of each bound outlet. So one id holds one outlet.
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

    /// Keeps `binding`.
    pub(crate) fn bind(&mut self, binding: IoIrqBinding) {
        let earlier = self.outlets.insert(binding.interrupt, binding.outlet);
        debug_assert!(earlier.is_none(), "a second binding for {binding:?}");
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
/// lv1 loads its io irq table from one global word, so every partition
/// shares it [OFW-4.93 lv1 a:0x2C06AC-0x2C06B8]. Whether the bind fails
/// also depends on the word at +8 of the bound outlet and on a second word
/// of that table [OFW-4.93 lv1 a:0x2C03F8-0x2C0424]
/// [OFW-4.93 lv1 a:0x2C0428-0x2C0438], and CellGov holds neither word.
/// When lv1's bind fails, the handler returns
/// [`cellgov_ps3_abi::lv1::io_irq_outlet::IO_IRQ_OUTLET_BUSY_R3`]
/// [OFW-4.93 lv1 a:0x2C0770-0x2C0778] [OFW-4.93 lv1 a:0x2C0940-0x2C0950].
/// That path does not destroy the outlet that the handler constructed
/// before the bind, and the constructor took the outlet's id from the
/// partition's free-id bitmap [OFW-4.93 lv1 a:0x2CA3DC-0x2CA3EC]. So a
/// failed call keeps an object id that no object of the hypervisor holds,
/// and that id changes the ids of later objects.
pub(crate) fn construct_and_bind(
    request: &HypercallRequest,
    firmware: Option<&str>,
    ports: &EventReceivePortState,
    bindings: &IoIrqBindingState,
    spes: &LogicalSpeState,
) -> HypercallDisposition {
    let interrupt = request.r(3);
    if bindings.outlet(interrupt).is_some() {
        return refuse(
            request,
            "an io irq outlet call for an interrupt id that an outlet is already bound to",
        );
    }
    let mut disposition = construct_outlet(request, firmware, ports, spes);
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
        what,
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
/// - the hypervisor already holds a port or an irq outlet with that id;
/// - an object id below that id is free, so lv1 would give the call that
///   lower id.
///
/// An id is free when it is at or above the source's first object id, no
/// port, irq outlet or logical SPE of the hypervisor holds it, and the
/// source does not name it as held by an object CellGov does not
/// construct.
pub(crate) fn construct_outlet(
    request: &HypercallRequest,
    firmware: Option<&str>,
    ports: &EventReceivePortState,
    spes: &LogicalSpeState,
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
    let calls = GAME_OS_IO_IRQ_OUTLETS
        .iter()
        .find(|calls| calls.firmware == firmware);
    let (Some(calls), Some(id)) = (
        calls,
        game_os_io_irq_outlet_id(firmware, request.pc, interrupt),
    ) else {
        return refuse(
            request,
            "an io irq outlet call whose outlet id no source gives for its address and interrupt id",
        );
    };
    // The outlet takes its id from the object table that holds the ports
    // too, so lv1 never gives it the id of a held port or outlet.
    let held = |id: u64| ports.port(id).is_some() || ports.outlet(id).is_some();
    if held(id) {
        return refuse(
            request,
            "an io irq outlet call whose outlet id the hypervisor already holds",
        );
    }
    // lv1 gives the lowest free id [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C], so
    // the captured id is lv1's answer only while each lower id is held.
    let free = |lower: &u64| {
        !held(*lower) && spes.spe(*lower).is_none() && !calls.unnamed_held_ids.contains(lower)
    };
    if (calls.first_object_id..id).any(|lower| free(&lower)) {
        return refuse(
            request,
            "an io irq outlet call while a lower object id is free, so lv1 would give it that id",
        );
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [id]);
    answer.push_change(InterruptChange::OutletConstructed(EventReceivePort::new(
        id,
    )));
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
