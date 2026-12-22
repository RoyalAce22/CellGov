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
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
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
/// - r3 names an event receive port, an irq outlet, an address space, the
///   logical PPE or a released id: [`CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3`].
/// - r3 names a type 1 SPE that the hypervisor holds: 0, and no state
///   changes.
///
/// For the type 1 SPE, the answer takes two facts of the doubleword at
/// +184, and both hold by construction:
/// - The bit that lv1's method needs before it acts,
///   [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`], is clear, so the method
///   returns 0 and changes nothing. The construct stores
///   [`LOGICAL_SPE_TYPE_1_FLAGS`] at +184, a value without the bit.
///   Of the type 1 writers of +184, only the SPE scheduler stores a value
///   with the bit, [`LOGICAL_SPE_TYPE_1_RUNNING_FLAGS`]
///   [OFW-4.93 lv1 a:0x3164CC-0x3164E0]. The scheduler stores it only on
///   an SPE from one of its two run lists [OFW-4.93 lv1 a:0x317CC0-0x317CE4]
///   [OFW-4.93 lv1 a:0x31808C-0x318098] [OFW-4.93 lv1 a:0x317FBC-0x317FC4].
///   Only the start method adds to those lists
///   [OFW-4.93 lv1 a:0x315794] [OFW-4.93 lv1 a:0x315854]
///   [OFW-4.93 lv1 a:0x317B40]. Only the worker of hypercall 99 calls the
///   start method [OFW-4.93 lv1 a:0x31C43C-0x31C460]. That worker has
///   four callers: hypercall 99 [OFW-4.93 lv1 a:0x31C53C] and three
///   functions [OFW-4.93 lv1 a:0x31CB60] [OFW-4.93 lv1 a:0x31CC50]
///   [OFW-4.93 lv1 a:0x31CD28] that only handlers of lv1's service
///   requests call [OFW-4.93 lv1 a:0x2B7F6C] [OFW-4.93 lv1 a:0x2B81D8]
///   [OFW-4.93 lv1 a:0x2B8378]. The hypervisor does not answer hypercall
///   99 and has no handler for those requests, so it holds no SPE that
///   the scheduler runs.
/// - The busy bit that makes lv1's lock helper return no-entry is clear,
///   as for hypercall 54 (see `docs/reference/facts/lv1/spe.md`, section
///   `destruct_logical_spe`).
///
/// [`LOGICAL_SPE_TYPE_1_FLAGS`]: cellgov_ps3_abi::lv1::spe::LOGICAL_SPE_TYPE_1_FLAGS
/// [`LOGICAL_SPE_TYPE_1_RUNNING_FLAGS`]: cellgov_ps3_abi::lv1::spe::LOGICAL_SPE_TYPE_1_RUNNING_FLAGS
/// [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`]: cellgov_ps3_abi::lv1::spe::CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT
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

#[cfg(test)]
#[path = "tests/clear_status_class_tests.rs"]
mod class_tests;
