//! Hypercall 207, `enable_logical_spe`.
//!
//! lv1 enables only an SPE whose doubleword at +192 is
//! [`ENABLE_LOGICAL_SPE_STATE`]. A type 1 SPE holds
//! [`LOGICAL_SPE_TYPE_1_STATE`] there, so lv1 refuses to enable it, and
//! the answer changes no state.
//!
//! [`ENABLE_LOGICAL_SPE_STATE`]: cellgov_ps3_abi::lv1::spe::ENABLE_LOGICAL_SPE_STATE
//! [`LOGICAL_SPE_TYPE_1_STATE`]: cellgov_ps3_abi::lv1::spe::LOGICAL_SPE_TYPE_1_STATE

use cellgov_ps3_abi::lv1::call::ENABLE_LOGICAL_SPE;
use cellgov_ps3_abi::lv1::spe::{
    enable_logical_spe_handler, ENABLE_LOGICAL_SPE_NO_ENTRY_R3, LOGICAL_SPE_TYPE_1,
};

use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::irq_plug::PlugState;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: ENABLE_LOGICAL_SPE,
    name: "enable_logical_spe",
    cost: None,
    handler: |request, input| enable(request, input.firmware, &PlugState::of(input)),
}];

fn no_entry() -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(
        ENABLE_LOGICAL_SPE_NO_ENTRY_R3,
        [],
    ))
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// Hypercall 207 for the SPE r3, with r4 to r10 cleared.
///
/// A type 1 SPE that the hypervisor holds passes the object and class
/// steps of lv1's handler. Its doubleword at +192 is not
/// [`ENABLE_LOGICAL_SPE_STATE`], so r3 gets
/// [`ENABLE_LOGICAL_SPE_NO_ENTRY_R3`]. No SPE call that the hypervisor
/// answers changes +192.
///
/// [`ENABLE_LOGICAL_SPE_STATE`]: cellgov_ps3_abi::lv1::spe::ENABLE_LOGICAL_SPE_STATE
///
/// r3 also gets [`ENABLE_LOGICAL_SPE_NO_ENTRY_R3`], with r4 to r10
/// cleared, when r3 names an event receive port, an irq outlet, an
/// address space or a released id: each fails the handler's class step.
///
/// The partition's object table holds objects that the hypervisor does
/// not keep. So the call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - the SPE is not type 1, whose doubleword at +192 no read gives.
pub(crate) fn enable(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &PlugState<'_>,
) -> HypercallDisposition {
    if firmware.is_none_or(|fw| enable_logical_spe_handler(fw).is_none()) {
        return refuse(
            request,
            "an SPE enable call at a firmware whose lv1 handler is not read",
        );
    }
    let id = request.r(3);
    let Some(spe) = state.spes.spe(id) else {
        if state.ports.port(id).is_some()
            || state.ports.outlet(id).is_some()
            || state.spaces.space(id).is_some()
            || state.ports.is_released(id)
        {
            return no_entry();
        }
        return refuse(
            request,
            "an SPE enable call whose spe id names no object CellGov holds",
        );
    };
    if spe.spe_type != LOGICAL_SPE_TYPE_1 {
        return refuse(
            request,
            "an SPE enable call on an SPE whose type's +192 doubleword no read gives",
        );
    }
    no_entry()
}

#[cfg(test)]
#[path = "tests/enable_tests.rs"]
mod tests;
