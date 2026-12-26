//! Hypercall 67, `get_spe_interrupt_status`: the call gives the interrupt
//! status of one interrupt class of a logical SPE.

use cellgov_ps3_abi::lv1::call::GET_SPE_INTERRUPT_STATUS;
use cellgov_ps3_abi::lv1::spe::interrupt_status::spe_interrupt_status_handler;
use cellgov_ps3_abi::lv1::spe::{
    CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT, SPE_CALL_BUSY_BITS, SPE_IRQ_CLASSES,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::SpeState;
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GET_SPE_INTERRUPT_STATUS,
    name: "get_spe_interrupt_status",
    cost: None,
    handler: |request, input| interrupt_status(request, input.firmware, input.groups.spe()),
}];

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// Hypercall 67: the interrupt status of the class r4 of the SPE r3 in r4,
/// with r5 to r10 cleared.
///
/// For an SPE that no call enabled, r3 and r4 get 0, and no state changes.
/// Without [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`], lv1's method gives
/// the status 0 and reads no register.
///
/// When the call fails, lv1 returns one of these statuses in r3:
/// - 0x0000_0002_FFFF_FFEF for a class above 2
///   [OFW-4.93 lv1 a:0x2FEB34-0x2FEB44];
/// - 0x0000_0001_FFFF_FFFA for an id that names no SPE
///   [OFW-4.93 lv1 a:0x2FEACC-0x2FEAD8].
///
/// On a failure, r4 is the doubleword that earlier code on that thread
/// left in a slot of lv1's stack. CellGov does not hold lv1's stack.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r4 is above 2, for which lv1's call fails;
/// - r3 names no SPE that the hypervisor holds;
/// - no read gives the doubleword at +184 of an SPE of that type;
/// - `enable_logical_spe` gave the SPE a physical SPU. lv1 then reads that
///   SPU's interrupt status, which CellGov does not hold, and copies it to
///   the SPE's shadow page.
///
/// Facts: `hcall:get_spe_interrupt_status`.
fn interrupt_status(
    request: &HypercallRequest,
    firmware: Option<&str>,
    group: &SpeState,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| spe_interrupt_status_handler(fw).is_some()) else {
        return refuse(
            request,
            "an SPE interrupt status call at a firmware whose lv1 handler is not read",
        );
    };
    if !usize::try_from(request.r(4)).is_ok_and(|class| class < SPE_IRQ_CLASSES) {
        return refuse(
            request,
            "an SPE interrupt status call for a class above 2, whose r4 lv1 leaves as a stack value",
        );
    }
    let Some(spe) = group.spes().spe(request.r(3)) else {
        return refuse(
            request,
            "an SPE interrupt status call on an spe id that names no SPE CellGov holds",
        );
    };
    if let Some(load) = group.segments().loads().get(&spe.id) {
        return super::segment_interrupt::status(request, load);
    }
    let Some(flags) = group
        .enabled()
        .flags(firmware, spe)
        .filter(|flags| flags & SPE_CALL_BUSY_BITS == 0)
    else {
        return refuse(
            request,
            "an SPE interrupt status call on an SPE whose type's +184 doubleword no read gives",
        );
    };
    if flags & CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT != 0 {
        return refuse(
            request,
            "an SPE interrupt status call on an enabled SPE, whose physical SPU's status CellGov does not hold",
        );
    }
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [0]))
}

#[cfg(test)]
#[path = "tests/interrupt_status_tests.rs"]
mod tests;
