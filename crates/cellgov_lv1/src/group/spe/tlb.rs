//! Hypercall 89, `invalidate_spe_tlb`: one invalidate of cached address
//! translations in an SPE's physical SPU, through the register of its
//! translation lookaside buffer (TLB).

use cellgov_ps3_abi::lv1::call::INVALIDATE_SPE_TLB;
use cellgov_ps3_abi::lv1::spe::tlb::{
    spe_tlb_handler, INVALIDATE_SPE_TLB_NO_ENTRY_R3, INVALIDATE_SPE_TLB_WRONG_STATE_R3,
};
use cellgov_ps3_abi::lv1::spe::{logical_spe_constructed_flags, LOGICAL_SPE_TYPE_0_STATE};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::enable::EnabledSpeState;
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: INVALIDATE_SPE_TLB,
    name: "invalidate_spe_tlb",
    cost: None,
    handler: |request, input| {
        let table = ObjectTable {
            ports: input.groups.interrupt().ports(),
            spes: input.groups.spe().spes(),
            spaces: input.groups.memory().spaces(),
        };
        invalidate_tlb(
            request,
            input.firmware,
            &table,
            input.groups.spe().enabled(),
        )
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
        what: unmodelled(what),
    })
}

/// Hypercall 89 for the SPE r3, with r4 to r10 cleared.
///
/// The answers, in lv1's order:
/// - r3 names an event receive port, an irq outlet, an address space, the
///   logical PPE or a released id: [`INVALIDATE_SPE_TLB_NO_ENTRY_R3`].
/// - r3 names an SPE of a type other than 0:
///   [`INVALIDATE_SPE_TLB_NO_ENTRY_R3`].
/// - r3 names a type 0 SPE that no call enabled:
///   [`INVALIDATE_SPE_TLB_WRONG_STATE_R3`].
/// - r3 names an enabled SPE: 0.
///
/// No answer changes state. For an enabled SPE, lv1 writes a register that
/// software cannot read [CBEA p:209]. The write only drops translations
/// that the SPU caches, and CellGov caches none for an SPU.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - no read gives the doubleword at +192 of an SPE of that type.
///
/// Facts: `hcall:invalidate_spe_tlb`.
fn invalidate_tlb(
    request: &HypercallRequest,
    firmware: Option<&str>,
    table: &ObjectTable<'_>,
    enabled: &EnabledSpeState,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| spe_tlb_handler(fw).is_some()) else {
        return refuse(
            request,
            "an SPE TLB invalidate at a firmware whose lv1 handler is not read",
        );
    };
    let spe = match table.held(firmware, request.r(3)) {
        Some(HeldObject::Spe(spe)) => spe,
        Some(_) => return status(INVALIDATE_SPE_TLB_NO_ENTRY_R3),
        None => {
            return refuse(
                request,
                "an SPE TLB invalidate whose spe id names no object CellGov holds",
            )
        }
    };
    // A new SPE holds the same doubleword at +184 and +192. Of the two,
    // `enable_logical_spe` changes only +184
    // [OFW-4.93 lv1 a:0x2FBC98-0x2FBCAC] [OFW-4.93 lv1 a:0x2F9740].
    match logical_spe_constructed_flags(firmware, spe.spe_type) {
        Some(LOGICAL_SPE_TYPE_0_STATE) => {}
        Some(_) => return status(INVALIDATE_SPE_TLB_NO_ENTRY_R3),
        None => {
            return refuse(
                request,
                "an SPE TLB invalidate on an SPE whose type's +192 doubleword no read gives",
            )
        }
    }
    if !enabled.enabled().contains_key(&spe.id) {
        return status(INVALIDATE_SPE_TLB_WRONG_STATE_R3);
    }
    status(zero_extended(LV1_SUCCESS))
}

#[cfg(test)]
#[path = "tests/tlb_tests.rs"]
mod tests;
