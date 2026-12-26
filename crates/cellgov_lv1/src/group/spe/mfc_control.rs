//! Hypercall 167, `logical_spu_get_mfc_control`: the call that reads one
//! of two privilege 2 registers of the physical SPU of a logical SPE.

use cellgov_ps3_abi::lv1::call::LOGICAL_SPU_GET_MFC_CONTROL;
use cellgov_ps3_abi::lv1::spe::mfc_control::{
    spu_get_mfc_control_handler, SPU_OUT_INTR_MBOX_OFFSET,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::segment_load::SegmentChange;
use super::SpeState;
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: LOGICAL_SPU_GET_MFC_CONTROL,
    name: "logical_spu_get_mfc_control",
    cost: None,
    handler: |request, input| get_mfc_control(request, input.firmware, input.groups.spe()),
}];

/// Hypercall 167: the register at the offset r4 of the SPE r3 in r4, with
/// r5 to r10 cleared.
///
/// The hypervisor answers one register, the outbound interrupt mailbox of a
/// type 1 SPE that runs a request, while the mailbox holds a word. r3 gets
/// 0, r4 gets the word, and the read empties the mailbox.
///
/// lv1 fails the call for an r3 that names no SPE or a type 0 SPE, for an
/// SPE with no physical SPU, and for another offset than the two it knows.
/// r4 of a failed call is a stack value that no source gives. So the call is
/// a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no type 1 SPE that runs a request;
/// - r4 is not [`SPU_OUT_INTR_MBOX_OFFSET`]. For `MFC_CNTL`, no source gives
///   the value while a request runs;
/// - the mailbox is empty.
///
/// [CBEA p:231 s:15.12] A read takes the word from the queue, and a read of the empty queue returns undefined data.
///
/// Facts: `topic:lv1.spe.get_mfc_control`.
fn get_mfc_control(
    request: &HypercallRequest,
    firmware: Option<&str>,
    group: &SpeState,
) -> HypercallDisposition {
    let refuse = |what| UnmodelledError::new(what).refusal(request);
    if firmware.and_then(spu_get_mfc_control_handler).is_none() {
        return refuse("an SPE register read at a firmware whose lv1 handler is not read");
    }
    let spe = request.r(3);
    let Some(load) = group.segments().loads().get(&spe) else {
        return refuse(
            "an SPE register read on an id that names no SPE with a program segment request, whose r4 lv1 leaves as a stack value or no source gives",
        );
    };
    if request.r(4) != SPU_OUT_INTR_MBOX_OFFSET {
        return refuse("an SPE register read of another register than SPU_Out_Intr_Mbox");
    }
    let Some(word) = load.mailbox else {
        return refuse("an SPE register read of an empty SPU_Out_Intr_Mbox");
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [u64::from(word)]);
    answer.push_change(SegmentChange::MailboxRead(spe));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/mfc_control_tests.rs"]
mod tests;
