//! Hypercall 66, `clear_spe_interrupt_status`.
//!
//! lv1's clear method changes nothing unless the SPE's doubleword at +184
//! holds [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`]. A type 1 SPE leaves
//! construct without that bit, so the answer changes no state. See
//! [`CLEAR_SPE_INTERRUPT_STATUS_HANDLERS`] for lv1's steps.
//!
//! [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`]: cellgov_ps3_abi::lv1::spe::CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT
//! [`CLEAR_SPE_INTERRUPT_STATUS_HANDLERS`]: cellgov_ps3_abi::lv1::spe::CLEAR_SPE_INTERRUPT_STATUS_HANDLERS

use cellgov_ps3_abi::lv1::call::CLEAR_SPE_INTERRUPT_STATUS;
use cellgov_ps3_abi::lv1::spe::{
    clear_spe_interrupt_status_handler, CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3,
    CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3, LOGICAL_SPE_TYPE_1, SPE_IRQ_CLASSES,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::irq_plug::PlugState;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: CLEAR_SPE_INTERRUPT_STATUS,
    name: "clear_spe_interrupt_status",
    cost: None,
    handler: |request, input| clear_status(request, input.firmware, &PlugState::of(input)),
}];

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

fn status(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 66 for the class r4 of the SPE r3, with r4 to r10 cleared.
///
/// The answers, in lv1's order:
/// - r4 is above 2: [`CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3`]. lv1 does not
///   read r3 on this path.
/// - r3 names an event receive port, an irq outlet, an address space or a
///   released id: [`CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3`].
/// - r3 names a type 1 SPE that the hypervisor holds: 0, and no state
///   changes.
///
/// For the type 1 SPE, the answer takes two facts of the doubleword at
/// +184 from construct [OFW-4.93 lv1 a:0x3157A4-0x3157B8]:
/// - The bit that lv1's method needs before it acts is clear, so the
///   method returns 0 and changes nothing.
/// - The busy bits that make lv1's lock helper return no-entry are clear,
///   as for hypercall 54.
///
/// The other callers of the writer of +184 [OFW-4.93 lv1 a:0x2F9738] are
/// not read. So the answer takes both facts as true for each held SPE.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - the SPE is not type 1, whose doubleword at +184 no read gives.
pub(crate) fn clear_status(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &PlugState<'_>,
) -> HypercallDisposition {
    if firmware.is_none_or(|fw| clear_spe_interrupt_status_handler(fw).is_none()) {
        return refuse(
            request,
            "an SPE interrupt status clear at a firmware whose lv1 handler is not read",
        );
    }
    if !usize::try_from(request.r(4)).is_ok_and(|class| class < SPE_IRQ_CLASSES) {
        return status(CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3);
    }
    let id = request.r(3);
    let Some(spe) = state.spes.spe(id) else {
        if state.ports.port(id).is_some()
            || state.ports.outlet(id).is_some()
            || state.spaces.space(id).is_some()
            || state.ports.is_released(id)
        {
            return status(CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3);
        }
        return refuse(
            request,
            "an SPE interrupt status clear whose spe id names no object CellGov holds",
        );
    };
    if spe.spe_type != LOGICAL_SPE_TYPE_1 {
        return refuse(
            request,
            "an SPE interrupt status clear on an SPE whose type's +184 doubleword no read gives",
        );
    }
    status(zero_extended(LV1_SUCCESS))
}

#[cfg(test)]
#[path = "tests/clear_status_tests.rs"]
mod tests;
