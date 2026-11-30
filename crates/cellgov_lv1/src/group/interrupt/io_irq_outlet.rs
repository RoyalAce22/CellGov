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

use cellgov_ps3_abi::lv1::call::CONSTRUCT_IO_IRQ_OUTLET;
use cellgov_ps3_abi::lv1::io_irq_outlet::{
    game_os_io_irq_outlet_id, io_irq_outlet_handler, GAME_OS_IO_IRQ_OUTLETS,
    IO_IRQ_INTERRUPT_ID_MAX, IO_IRQ_OUTLET_ID_R3,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::event_port::{EventReceivePort, EventReceivePortState};
use super::InterruptChange;
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: CONSTRUCT_IO_IRQ_OUTLET,
    name: "construct_io_irq_outlet",
    cost: None,
    handler: |request, input| {
        construct_outlet(request, input.firmware, input.groups.interrupt().ports())
    },
}];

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
/// - the hypervisor holds no port or irq outlet with one of the capture's
///   lower ids, so lv1 would give the call that lower id.
pub(crate) fn construct_outlet(
    request: &HypercallRequest,
    firmware: Option<&str>,
    ports: &EventReceivePortState,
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
    let Some(id) = game_os_io_irq_outlet_id(firmware, request.pc, interrupt) else {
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
    // the captured id is lv1's answer only once each lower captured id is
    // taken.
    if GAME_OS_IO_IRQ_OUTLETS
        .iter()
        .filter(|calls| calls.firmware == firmware)
        .flat_map(|calls| calls.outlets)
        .any(|call| call.id < id && !held(call.id))
    {
        return refuse(
            request,
            "an io irq outlet call before the calls whose outlets take the lower captured ids",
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
