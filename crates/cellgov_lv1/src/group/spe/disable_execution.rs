//! Hypercall 137, `disable_spe_execution_locked`: the call that ends the
//! request of a started type 1 SPE.

use cellgov_ps3_abi::lv1::call::DISABLE_SPE_EXECUTION_LOCKED;
use cellgov_ps3_abi::lv1::spe::disable_execution::{
    disable_spe_execution_handler, DISABLE_SPE_EXECUTION_NO_ENTRY_R3,
    DISABLE_SPE_EXECUTION_WRONG_STATE_R3,
};
use cellgov_ps3_abi::lv1::spe::{logical_spe_constructed_flags, LOGICAL_SPE_TYPE_1_STATE};

use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: DISABLE_SPE_EXECUTION_LOCKED,
    name: "disable_spe_execution_locked",
    cost: None,
    handler: |request, input| {
        let table = ObjectTable {
            ports: input.groups.interrupt().ports(),
            spes: input.groups.spe().spes(),
            spaces: input.groups.memory().spaces(),
        };
        disable_execution(request, input.firmware, &table)
    },
}];

fn status(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// Hypercall 137 for the SPE r3, with r4 to r10 cleared.
///
/// The answers:
/// - r3 names a type 1 SPE: [`DISABLE_SPE_EXECUTION_WRONG_STATE_R3`]. Only
///   hypercall 99 and some of lv1's service requests start a type 1 SPE,
///   and the hypervisor answers none of those.
/// - r3 names an SPE of another type, an event receive port, an irq
///   outlet, an address space, the logical PPE or a released id:
///   [`DISABLE_SPE_EXECUTION_NO_ENTRY_R3`].
///
/// No answer changes state.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - no read gives the doubleword at +192 of an SPE of that type;
/// - r3 names another object than a type 1 SPE, and the hypervisor never
///   held a type 1 SPE.
///
/// Facts: `hcall:disable_spe_execution_locked`, `lv1.spe.clear_spe_interrupt_status.5`,
/// `lv1.spe.clear_spe_interrupt_status.6`, `lv1.spe.clear_spe_interrupt_status.7`.
fn disable_execution(
    request: &HypercallRequest,
    firmware: Option<&str>,
    table: &ObjectTable<'_>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| disable_spe_execution_handler(fw).is_some()) else {
        return refuse(
            request,
            "an SPE execution disable at a firmware whose lv1 handler is not read",
        );
    };
    match table.held(firmware, request.r(3)) {
        Some(HeldObject::Spe(spe)) => match logical_spe_constructed_flags(firmware, spe.spe_type) {
            Some(LOGICAL_SPE_TYPE_1_STATE) => return status(DISABLE_SPE_EXECUTION_WRONG_STATE_R3),
            Some(_) => {}
            None => {
                return refuse(
                    request,
                    "an SPE execution disable on an SPE whose type's +192 doubleword no read gives",
                )
            }
        },
        Some(_) => {}
        None => {
            return refuse(
                request,
                "an SPE execution disable whose spe id names no object CellGov holds",
            )
        }
    }
    // Before its lookup, the worker makes the caller's partition check and
    // tests a flag of a global object [OFW-4.93 lv1 a:0x31BE84-0x31BEB4].
    // Only a type 1 construct answer shows that both checks pass.
    if !table.spes.type_1_constructed() {
        return refuse(
            request,
            "an SPE execution disable on an object other than a type 1 SPE before any type 1 construct answer, so the worker's flag check is not known to pass",
        );
    }
    status(DISABLE_SPE_EXECUTION_NO_ENTRY_R3)
}

#[cfg(test)]
#[path = "tests/disable_execution_tests.rs"]
mod tests;
