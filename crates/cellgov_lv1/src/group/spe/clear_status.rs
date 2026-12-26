//! Hypercall 66, `clear_spe_interrupt_status`.
//!
//! lv1's clear method changes nothing unless the SPE's doubleword at +184
//! holds [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`]. An SPE leaves
//! construct without that bit, so the answer changes no state. See
//! [`CLEAR_SPE_INTERRUPT_STATUS_HANDLERS`] for lv1's steps.
//!
//! [`CLEAR_SPE_INTERRUPT_STATUS_HANDLERS`]: cellgov_ps3_abi::lv1::spe::CLEAR_SPE_INTERRUPT_STATUS_HANDLERS

use cellgov_ps3_abi::lv1::call::CLEAR_SPE_INTERRUPT_STATUS;
use cellgov_ps3_abi::lv1::spe::{
    clear_spe_interrupt_status_handler, CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT,
    CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3, CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3,
    SPE_CALL_BUSY_BITS, SPE_IRQ_CLASSES,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::enable::EnabledSpeState;
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::irq_plug::PlugState;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: CLEAR_SPE_INTERRUPT_STATUS,
    name: "clear_spe_interrupt_status",
    cost: None,
    handler: |request, input| {
        let running = super::segment_interrupt::clear;
        if let Some(answer) = running(request, input.groups.spe(), input.storage) {
            return answer;
        }
        clear_status(
            request,
            input.firmware,
            &PlugState::of(input),
            input.groups.spe().enabled(),
        )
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

fn status(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 66 for the class r4 of the SPE r3, with r4 to r10 cleared.
///
/// The handler first gives the call to [`super::segment_interrupt::clear`],
/// which answers an SPE that runs a segment request and clears bits of its
/// status.
///
/// The answers, in lv1's order:
/// - r4 is above 2: [`CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3`]. lv1 does not
///   read r3 on this path.
/// - r3 names an event receive port, an irq outlet, an address space, the
///   logical PPE or a released id: [`CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3`].
/// - r3 names an SPE that the hypervisor holds and that no call enabled:
///   0, and no state changes.
///
/// The last answer rests on two kinds of clear bits in the SPE's
/// doubleword at +184:
/// - [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`]: without it, lv1's method
///   returns 0 and changes nothing. A type 0 SPE gets the bit from
///   `enable_logical_spe`. A type 1 SPE gets it only from lv1's SPE
///   scheduler, after hypercall 99 or one of lv1's service requests
///   started the SPE. The hypervisor answers only hypercall 99 of those.
/// - the busy bits of lv1's lock helper, as for hypercall 54.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - no read gives the doubleword at +184 of an SPE of that type;
/// - `enable_logical_spe` gave the SPE a physical SPU. lv1 then clears
///   bits of that SPU's interrupt status, which CellGov does not hold.
///
/// Facts: `hcall:clear_spe_interrupt_status`, `hcall:destruct_logical_spe`.
pub(crate) fn clear_status(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &PlugState<'_>,
    enabled: &EnabledSpeState,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| clear_spe_interrupt_status_handler(fw).is_some())
    else {
        return refuse(
            request,
            "an SPE interrupt status clear at a firmware whose lv1 handler is not read",
        );
    };
    if !usize::try_from(request.r(4)).is_ok_and(|class| class < SPE_IRQ_CLASSES) {
        return status(CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3);
    }
    let table = ObjectTable {
        ports: state.ports,
        spes: state.spes,
        spaces: state.spaces,
    };
    let spe = match table.held(firmware, request.r(3)) {
        Some(HeldObject::Spe(spe)) => spe,
        Some(_) => return status(CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3),
        None => {
            return refuse(
                request,
                "an SPE interrupt status clear whose spe id names no object CellGov holds",
            )
        }
    };
    let Some(flags) = enabled
        .flags(firmware, spe)
        .filter(|flags| flags & SPE_CALL_BUSY_BITS == 0)
    else {
        return refuse(
            request,
            "an SPE interrupt status clear on an SPE whose type's +184 doubleword no read gives",
        );
    };
    if flags & CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT != 0 {
        return refuse(
            request,
            "an SPE interrupt status clear on an enabled SPE, whose physical SPU's status CellGov does not hold",
        );
    }
    status(zero_extended(LV1_SUCCESS))
}

#[cfg(test)]
#[path = "tests/clear_status_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/clear_status_class_tests.rs"]
mod class_tests;
