//! The class 2 interrupt of a type 1 SPE that runs a program segment
//! request, as the partition's calls read, clear and end it.
//!
//! lv1 keeps the status in its interrupt object of the class. It adds a bit
//! when the physical SPU sends the interrupt, and the clear call removes it.
//! The only bit that CellGov's SPE sets is that of the outbound interrupt
//! mailbox.
//!
//! Facts: `topic:lv1.spe.type_1_interrupts`.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_by_id, LOGICAL_SPE_TYPE_1};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv2::spu::raw_spu::INT_STAT_MAILBOX;

use super::segment_completion::{MAILBOX_CLASS, MAILBOX_STATUS_COPY};
use super::segment_load::{SegmentChange, SegmentLoad};
use super::shadow::doubleword_write;
use super::{LogicalSpe, SpeState};
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::request::HypercallRequest;

const OTHER_CLASS: UnmodelledError = UnmodelledError::new(
    "an interrupt status call of class 0 or 1 on an SPE that runs a request, whose program CellGov does not run",
);

const FULL_MAILBOX: UnmodelledError = UnmodelledError::new(
    "an SPE interrupt status clear of the mailbox bit before the partition reads the mailbox word, which sets the bit again",
);

const NO_SHADOW_PAGE: UnmodelledError = UnmodelledError::new(
    "an SPE interrupt status clear whose shadow page CellGov holds no storage for",
);

/// The answer of hypercall 67 for the class r4 of the SPE of `load`: the
/// kept status in r4. lv1 reads no register of the SPU and writes no copy.
///
/// The call is a refusal for the classes 0 and 1. The SPE program can cause
/// an interrupt of these classes, and CellGov does not run it.
pub(super) fn status(request: &HypercallRequest, load: &SegmentLoad) -> HypercallDisposition {
    if request.r(4) != MAILBOX_CLASS as u64 {
        return OTHER_CLASS.refusal(request);
    }
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(
        zero_extended(LV1_SUCCESS),
        [load.status],
    ))
}

/// The answer of hypercall 66 for the class r4 of the SPE `spe`, which runs
/// the request of `load`: the bits of r5 leave the status, and lv1 copies
/// what remains to the shadow page.
///
/// The call is a refusal in these cases:
/// - the class is 0 or 1, as in [`status`];
/// - r5 names the mailbox bit while the mailbox holds a word. The SPU then
///   sets the bit again, and lv1 gets a new interrupt at a time that no
///   source gives;
/// - `storage` does not hold the shadow page.
pub(super) fn clear(
    request: &HypercallRequest,
    spe: &LogicalSpe,
    load: &SegmentLoad,
    storage: &GuestMemory,
) -> HypercallDisposition {
    let bits = request.r(5);
    if request.r(4) != MAILBOX_CLASS as u64 {
        return OTHER_CLASS.refusal(request);
    }
    // [CBEA p:268 s:21.5.3] The status bit M is set whenever the outbound interrupt mailbox is not empty.
    if load.mailbox.is_some() && bits & INT_STAT_MAILBOX != 0 {
        return FULL_MAILBOX.refusal(request);
    }
    let at = spe.shadow_real + MAILBOX_STATUS_COPY;
    let Some(copy) = doubleword_write(request, storage, at, load.status & !bits) else {
        return NO_SHADOW_PAGE.refusal(request);
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.effects.push(copy);
    answer.push_change(SegmentChange::StatusCleared { spe: spe.id, bits });
    HypercallDisposition::Answered(answer)
}

/// Whether the node of the irq outlet `outlet` gives the outlet another
/// event at an end of interrupt, or `None` when `outlet` is not an outlet of
/// a type 1 SPE.
///
/// lv1 gives the event while the kept status holds a bit of the class's
/// mask. The status holds a bit only for class 2, and only while the SPE
/// runs a request: the construct and the end of a request leave it 0.
pub(crate) fn type_1_spe_node_raise(group: &SpeState, firmware: &str, outlet: u64) -> Option<bool> {
    let type_1 = group.spes().spes().values();
    type_1
        .filter(|spe| spe.spe_type == LOGICAL_SPE_TYPE_1)
        .find_map(|spe| {
            let outlets = game_os_spe_by_id(firmware, spe.id)?.outlets;
            let class = outlets.iter().position(|&id| id == outlet)?;
            let status = match group.segments().loads().get(&spe.id) {
                Some(load) if class == MAILBOX_CLASS => load.status,
                _ => 0,
            };
            let mask = group.masks().masks().get(&(spe.id, class as u64));
            Some(mask.is_some_and(|mask| mask.mask & status != 0))
        })
}

#[cfg(test)]
#[path = "tests/segment_interrupt_tests.rs"]
mod tests;
